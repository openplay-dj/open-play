mod mixer;
use super::{Arc, BufReader, File, Library, Path, PathBuf, Row, VERSION, fs, io, path};
pub use mixer::StoredMixer;
use std::path::Component;
use std::time::{SystemTime, UNIX_EPOCH};

// Keep the JSON self-contained. Share identical thumbnails as each row arrives
// so large crates never need one in-memory copy per song during restore.
pub(super) fn read_rows<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Vec<Arc<Row>>, D::Error> {
    struct Rows;
    impl<'de> serde::de::Visitor<'de> for Rows {
        type Value = Vec<Arc<Row>>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list of library tracks")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            let mut covers = std::collections::HashSet::<Arc<[u8]>>::new();
            while let Some(mut row) = seq.next_element::<Row>()? {
                if let Some(cover) = &mut row.tags.cover {
                    if let Some(shared) = covers.get(&cover.0) {
                        cover.0 = shared.clone();
                    } else {
                        covers.insert(cover.0.clone());
                    }
                }
                rows.push(Arc::new(row));
            }
            Ok(rows)
        }
    }
    reader.deserialize_seq(Rows)
}

impl Row {
    pub(crate) fn backup_path(path: &Path) -> bool {
        path.is_absolute()
            && path.file_name().is_some()
            && path
                .to_str()
                .is_some_and(|s| !s.contains('\0') && !s.ends_with('/'))
            && !path.components().any(|c| c == Component::ParentDir)
    }

    fn backup_ready(&self) -> bool {
        // Keep disconnected volumes valid. Do not open, resolve or copy any track.
        let clean = |s: &str| !s.contains(char::is_control) && s.chars().count() <= 512;
        let tags = &self.tags;
        let duration = if self.seconds > 0. {
            self.seconds
        } else {
            86400.
        };
        self.valid()
            && Self::backup_path(&self.path)
            && clean(&tags.title)
            && clean(&tags.album)
            && clean(&tags.artist)
            && self
                .key
                .as_deref()
                .is_none_or(|k| clean(k) && crate::key::Key::parse(k).is_some())
            && self.seconds <= 86400.
            && self.marks_fit(duration)
    }
}

impl Library {
    pub(super) fn decode(reader: File, path: &Path) -> Result<Self, String> {
        let mut library: Self = serde_json::from_reader(BufReader::new(reader))
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if library.version != VERSION {
            return Err(format!("Unsupported library version {}", library.version));
        }
        library.check_metadata()?;
        let by_path = Arc::make_mut(&mut library.by_path);
        for (index, row) in library.rows.iter().enumerate() {
            if !row.valid() {
                return Err(format!("Invalid library row {}", index + 1));
            }
            if by_path.insert(row.path.clone(), index).is_some() {
                return Err(format!("Duplicate library path {}", row.path.display()));
            }
        }
        Ok(library)
    }

    fn check_metadata(&self) -> Result<(), String> {
        if self
            .track_sort
            .is_some_and(|(column, _)| !self.columns.contains(column))
        {
            return Err("The library sort column is hidden.".into());
        }
        self.validate_alternates()?;
        self.validate_crates()?;
        self.validate_scratch_banks()?;
        self.validate_setlist()?;
        if !self.auto_gain.valid() {
            return Err("Invalid Auto Gain reference".into());
        }
        if !self.import_analysis.valid() {
            return Err("Invalid import analysis fields or BPM range.".into());
        }
        if !self.mixer.settings.valid() {
            return Err("Invalid mixer settings.".into());
        }
        Ok(())
    }

    fn check_backup(&self) -> Result<(), String> {
        self.check_metadata()?;
        if self.selected_row.is_some_and(|id| id >= self.rows.len()) {
            return Err("Invalid selected track in backup.".into());
        }
        if !self.session.valid(&self.rows) {
            return Err("Invalid saved deck or position in backup.".into());
        }
        for (index, row) in self.rows.iter().enumerate() {
            if !row.backup_ready() || self.index(&row.path) != Some(index) {
                return Err(format!(
                    "Invalid track metadata in backup row {}.",
                    index + 1
                ));
            }
        }
        Ok(())
    }

    pub fn read_backup(path: &Path) -> Result<Self, String> {
        let meta = fs::symlink_metadata(path).map_err(|e| format!("Cannot locate backup: {e}"))?;
        if !meta.is_file() {
            return Err("Select a regular Open Play backup file.".into());
        }
        let reader = File::open(path).map_err(|e| format!("Cannot open backup: {e}"))?;
        let staged = Self::decode(reader, path)?;
        staged.check_backup()?;
        Ok(staged)
    }

    pub fn export_backup(&self, path: &Path) -> Result<(), String> {
        let dest = path::absolute(path).map_err(|e| format!("Invalid backup path: {e}"))?;
        if !dest
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            return Err("Choose a new .json backup filename.".into());
        }
        if self
            .file
            .as_ref()
            .is_some_and(|p| path::absolute(p).is_ok_and(|live| live == dest))
            || self.index(&dest).is_some()
        {
            return Err("Choose a different file from the library or a music source.".into());
        }
        self.check_backup()?;
        self.write_atomic(&dest, false).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => "Backup already exists. Choose a new name.".into(),
            _ => format!("Cannot export backup: {e}"),
        })
    }

    // The staged library has no save destination until the replacement succeeds.
    pub fn install_backup(&mut self, current: &Library) -> Result<Option<PathBuf>, String> {
        self.mixer.restore_gains(current.mixer.settings);
        self.check_backup()?;
        let Some(path) = &current.file else {
            self.file = None;
            return Ok(None);
        };
        if self.index(path).is_some() || current.index(path).is_some() {
            return Err("The library file is also a track. Restore cancelled.".into());
        }
        match fs::symlink_metadata(path) {
            Ok(m) if !m.is_file() => {
                return Err("The library destination is not a regular file.".into());
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("Cannot check library: {e}"));
            }
            _ => {}
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let recovery = path.with_file_name(format!("open-play-before-restore-{stamp}.json"));
        current
            .export_backup(&recovery)
            .map_err(|e| format!("Cannot create recovery copy. {e}"))?;
        if let Err(e) = self.write_atomic(path, true) {
            return Err(format!(
                "Restore failed: {e}. Recovery copy at {}",
                recovery.display()
            ));
        }
        self.file = Some(path.clone());
        Ok(Some(recovery))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_keeps_sources_detached_and_preserves_previous_library() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("openplay-backup-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let live = root.join("library.json");
        let backup = root.join("take.json");
        let absent = root.join("offline.wav");
        let mut current = Library::open(Some(live.clone()))?;
        current.add(absent.clone());
        current.set_preview(0, &[[0.5, 1., 0.]], 12.);
        current.edit_row(0).cues[0] = Some(3.);
        current.export_backup(&backup)?;
        let bytes = fs::read(&backup).unwrap();
        current.edit_row(0).cues[0] = Some(6.);
        current.save()?;
        assert!(current.export_backup(&backup).is_err());
        assert!(current.export_backup(&live).is_err());
        let mut staged = Library::read_backup(&backup)?;
        let mut invalid = staged.clone();
        invalid.mixer.settings.amount = 1.1;
        let unchanged = fs::read(&live).unwrap();
        assert!(invalid.install_backup(&current).is_err());
        assert_eq!(fs::read(&live).unwrap(), unchanged);
        assert!(staged.file.is_none());
        let rollback = staged.install_backup(&current)?.unwrap();
        assert_eq!(Library::read_backup(&rollback)?.rows[0].cues[0], Some(6.));
        assert_eq!(fs::read(&live).unwrap(), bytes);
        staged.edit_row(0).cues[0] = Some(9.);
        staged.save()?;
        assert_eq!(Library::open(Some(live))?.rows[0].cues[0], Some(9.));
        assert_eq!(fs::read(&backup).unwrap(), bytes);
        assert!(!absent.exists());
        fs::remove_dir_all(root).unwrap();
        Ok(())
    }

    #[test]
    fn backup_rejects_invalid_references_metadata_and_state() {
        use serde_json::json;
        let path =
            std::env::temp_dir().join(format!("openplay-bad-backup-{}.json", std::process::id()));
        assert!(!path.exists());
        assert!(Library::read_backup(&path).is_err());
        assert!(Library::read_backup(path.parent().unwrap()).is_err());
        let row = json!({"path":path.with_extension("wav"),"seconds":2.0,"overview":[[64,32,255]]});
        let original = json!({"version":1,"rows":[row]});
        fs::write(&path, original.to_string()).unwrap();
        assert!(Library::read_backup(&path).is_ok());
        for (key, bad) in [
            ("version", json!(2)),
            ("selected_row", json!(1)),
            ("rows", json!([row, row])),
            (
                "session",
                json!({"decks":[null,null,null,{"row":1,"seconds":0.}]}),
            ),
            ("crates", json!([{"name":"Opening","tracks":[1]}])),
            ("mixer", json!({"amount":-1})),
        ] {
            let mut value = original.clone();
            value[key] = bad;
            fs::write(&path, value.to_string()).unwrap();
            assert!(Library::read_backup(&path).is_err(), "{key}");
        }
        for (key, bad) in [
            ("cues", json!(null)),
            (
                "cues",
                json!([null, null, null, null, null, null, null, 3.]),
            ),
            ("path", json!("relative.wav")),
            ("path", json!(path.join("../bad.wav"))),
            ("overview", json!([[300, 0, 0]])),
            ("tags", json!({"title":"bad\nlabel"})),
        ] {
            let mut value = original.clone();
            value["rows"][0][key] = bad;
            fs::write(&path, value.to_string()).unwrap();
            assert!(Library::read_backup(&path).is_err(), "{key}");
        }
        fs::remove_file(path).unwrap();
    }
}
