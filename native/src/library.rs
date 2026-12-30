use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{self, Path, PathBuf};
use std::sync::Arc;

mod alternate;
mod backup;
mod columns;
mod crates;
mod interrupted;
mod pads;
pub mod playlist;
mod row;
mod scratch;
mod setlist;
pub mod smart;
pub use columns::{Column, Columns};
pub use crates::{Crate, CrateSort};
pub use row::Row;
pub use scratch::ScratchSlot;
pub use setlist::{Play, Session};

const VERSION: u32 = 1;
const BINS: usize = 240;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    version: u32,
    #[serde(deserialize_with = "backup::read_rows")]
    pub rows: Vec<Arc<Row>>,
    // The append-only row survives sorting, filtering and relinking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_row: Option<usize>,
    #[serde(default, skip_serializing_if = "Columns::is_default")]
    pub columns: Columns,
    /// All tracks and smart crates share this order. True means descending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_sort: Option<(Column, bool)>,
    #[serde(default)]
    pub crate_sort: CrateSort,
    #[serde(
        default,
        skip_serializing_if = "crate::studio::ImportAnalysis::is_default"
    )]
    pub import_analysis: crate::studio::ImportAnalysis,
    #[serde(
        default,
        skip_serializing_if = "crate::studio::gain::AutoGain::is_default"
    )]
    pub auto_gain: crate::studio::gain::AutoGain,
    #[serde(default)]
    pub instant_doubles: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protect_seek: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maintain_sync_on_load: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bar_sync: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub playback_shift: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub play_from_first_cue: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chronological_pads: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vertical_waves: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_library_waves: bool,
    #[serde(default, skip_serializing_if = "scratch::empty")]
    pub scratch_banks: [[ScratchSlot; 8]; 4],
    #[serde(default)]
    pub platter_speed: crate::studio::PlatterSpeed,
    #[serde(default)]
    pub division: crate::engine::Division,
    #[serde(default)]
    pub session: crate::studio::session::Session,
    #[serde(default)]
    pub mixer: backup::StoredMixer,
    #[serde(default)]
    pub routes: [crate::engine::Route; 4],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    crates: Vec<Crate>,
    #[serde(default)]
    pub retain_prepared: bool,
    #[serde(default)]
    prepared: Arc<Vec<usize>>,
    #[serde(default)]
    history: Arc<Vec<Play>>,
    #[serde(default)]
    sessions: Arc<Vec<Session>>,
    #[serde(skip)]
    file: Option<PathBuf>,
    #[serde(skip)]
    by_path: Arc<HashMap<PathBuf, usize>>,
    #[serde(skip)]
    pub(crate) path_revision: u64,
}

impl Library {
    pub fn open(file: Option<PathBuf>) -> Result<Self, String> {
        let mut library = Self {
            version: VERSION,
            rows: Vec::new(),
            selected_row: None,
            columns: Columns::default(),
            track_sort: None,
            crate_sort: CrateSort::default(),
            import_analysis: Default::default(),
            auto_gain: Default::default(),
            instant_doubles: false,
            protect_seek: false,
            maintain_sync_on_load: false,
            bar_sync: false,
            playback_shift: false,
            play_from_first_cue: false,
            chronological_pads: false,
            vertical_waves: false,
            hide_library_waves: false,
            scratch_banks: Default::default(),
            platter_speed: Default::default(),
            division: Default::default(),
            session: Default::default(),
            mixer: Default::default(),
            routes: Default::default(),
            crates: Vec::new(),
            retain_prepared: false,
            prepared: Arc::default(),
            history: Arc::default(),
            sessions: Arc::default(),
            file: None,
            by_path: Arc::default(),
            path_revision: 0,
        };
        if let Some(path) = &file {
            match File::open(path) {
                Ok(reader) => library = Self::decode(reader, path)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot open {}: {e}", path.display())),
            }
        }
        library.selected_row = library.selected_row.filter(|&id| id < library.rows.len());
        library.file = file;
        Ok(library)
    }

    pub fn index(&self, path: &Path) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    pub fn add(&mut self, path: PathBuf) -> usize {
        let path = path::absolute(&path).unwrap_or(path);
        if let Some(index) = self.index(&path) {
            return index;
        }
        let index = self.rows.len();
        Arc::make_mut(&mut self.by_path).insert(path.clone(), index);
        self.rows.push(Arc::new(Row::new(path)));
        self.path_revision = self.path_revision.wrapping_add(1);
        index
    }

    pub fn edit_row(&mut self, index: usize) -> &mut Row {
        Arc::make_mut(&mut self.rows[index])
    }

    pub fn check_source(
        &self,
        index: usize,
        digest: [u8; 32],
        overview: &[[f32; 3]],
        seconds: f64,
    ) -> Result<(), String> {
        let row = self.rows.get(index).ok_or("Missing library row")?;
        // An offline backup can hold marks before the duration is known.
        // Check the decoded length before a relink can invalidate future backups.
        if !row.marks_fit(seconds) {
            return Err("Audio ends before a saved cue or loop. Locate the original track.".into());
        }
        if let Some(saved) = row.pcm_sha256 {
            return if saved == digest {
                Ok(())
            } else {
                Err("Different audio. Relink the original before reusing this path.".into())
            };
        }
        // Older rows can be missing analysis. A preview is a guard against obvious
        // mismatches, not proof that two sources are byte-for-byte identical.
        if (row.seconds > 0. && (row.seconds - seconds).abs() > 0.001)
            || (!row.overview.is_empty() && !preview::matches(&row.overview, overview))
        {
            return Err(
                "Different audio. Locate the original or import this file separately.".into(),
            );
        }
        Ok(())
    }

    pub fn relink(&mut self, index: usize, path: PathBuf) -> Result<(), String> {
        if self.move_reference(index, path)? {
            let row = self.edit_row(index);
            row.overview = Arc::default();
            row.seconds = 0.0;
        }
        Ok(())
    }

    pub(crate) fn move_reference(&mut self, index: usize, path: PathBuf) -> Result<bool, String> {
        let row = self.rows.get(index).ok_or("Missing library row")?;
        let path = path::absolute(path).map_err(|e| e.to_string())?;
        if row.path == path {
            return Ok(false);
        }
        if self.by_path.contains_key(&path) {
            return Err("That file is already in the library.".into());
        }
        let by_path = Arc::make_mut(&mut self.by_path);
        by_path.remove(&row.path);
        by_path.insert(path.clone(), index);
        self.edit_row(index).path = path;
        self.path_revision = self.path_revision.wrapping_add(1);
        Ok(true)
    }

    pub fn set_preview(&mut self, index: usize, overview: &[[f32; 3]], seconds: f64) {
        let Some(row) = self.rows.get_mut(index).map(Arc::make_mut) else {
            return;
        };
        row.seconds = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        row.overview = preview::compact(overview);
        self.session.clamp_position(index, row.seconds);
    }

    // A write owns a stable view of the rows. Edits copy only the affected
    // row. Dropping the runtime index here avoids copying it on the next add.
    pub fn save_task(&self) -> impl FnOnce() -> Result<(), String> + Send + 'static {
        let mut snapshot = self.clone();
        snapshot.by_path = Arc::default();
        move || snapshot.save()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        self.write_atomic(path, true)
            .map_err(|e| format!("Cannot save {}: {e}", path.display()))
    }

    fn write_atomic(&self, path: &Path, replace: bool) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let pid = std::process::id();
        let mut temp = path.with_added_extension(format!("{pid}.tmp"));
        let mut suffix = 0u32;
        let file = loop {
            match File::create_new(&temp) {
                Ok(file) => break file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && suffix < 64 => {
                    suffix += 1;
                    temp = path.with_added_extension(format!("{pid}.{suffix}.tmp"));
                }
                Err(e) => return Err(e),
            }
        };
        let result = (|| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer(&mut writer, self)?;
            writer.flush()?;
            writer.get_ref().sync_all()?;
            drop(writer);
            if replace {
                fs::rename(&temp, path)
            } else {
                // Publish only completed snapshots, never clobber a concurrent export.
                fs::hard_link(&temp, path)
            }
        })();
        if !replace || result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

mod preview;
#[cfg(test)]
mod tests;
