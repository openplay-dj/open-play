use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{self, Path, PathBuf};
use std::sync::Arc;

mod crates;
pub use crates::Crate;

const VERSION: u32 = 1;
const BINS: usize = 240;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub path: PathBuf,
    #[serde(with = "preview")]
    pub overview: Arc<[[f32; 3]]>,
    pub seconds: f64,
    #[serde(default)]
    pub bpm: Option<f64>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub tags: crate::media::tags::Tags,
    #[serde(default)]
    pub cues: [Option<f64>; 8],
    #[serde(default)]
    pub timing: crate::studio::timing::Timing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    version: u32,
    pub rows: Vec<Row>,
    #[serde(default)]
    pub session: crate::studio::session::Session,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    crates: Vec<Crate>,
    #[serde(skip)]
    file: Option<PathBuf>,
    #[serde(skip)]
    by_path: Arc<HashMap<PathBuf, usize>>,
}

impl Library {
    pub fn open(file: Option<PathBuf>) -> Result<Self, String> {
        let mut library = Self {
            version: VERSION,
            rows: Vec::new(),
            session: Default::default(),
            crates: Vec::new(),
            file: None,
            by_path: Arc::default(),
        };
        if let Some(path) = &file {
            match File::open(path) {
                Ok(reader) => {
                    library = serde_json::from_reader(BufReader::new(reader))
                        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
                    if library.version != VERSION {
                        return Err(format!("Unsupported library version {}", library.version));
                    }
                    library.validate_crates()?;
                    let by_path = Arc::make_mut(&mut library.by_path);
                    for (index, row) in library.rows.iter().enumerate() {
                        if !row.path.is_absolute()
                            || !row.seconds.is_finite()
                            || row.seconds < 0.0
                            || !row.timing.valid()
                            || row.cues.iter().flatten().any(|v| !v.is_finite() || *v < 0.)
                            || row.bpm.is_some_and(|v| !(1.0..=999.).contains(&v))
                        {
                            return Err(format!("Invalid library row {}", index + 1));
                        }
                        if by_path.insert(row.path.clone(), index).is_some() {
                            return Err(format!("Duplicate library path {}", row.path.display()));
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot open {}: {e}", path.display())),
            }
        }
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
        self.rows.push(Row {
            path,
            overview: Arc::default(),
            seconds: 0.0,
            bpm: None,
            cues: [None; 8],
            key: None,
            tags: Default::default(),
            timing: Default::default(),
        });
        index
    }

    pub fn relink(&mut self, index: usize, path: PathBuf) -> Result<(), String> {
        let row = self.rows.get_mut(index).ok_or("Missing library row")?;
        let path = path::absolute(path).map_err(|e| e.to_string())?;
        if row.path == path {
            return Ok(());
        }
        if self.by_path.contains_key(&path) {
            return Err("That file is already in the library.".into());
        }
        let by_path = Arc::make_mut(&mut self.by_path);
        by_path.remove(&row.path);
        by_path.insert(path.clone(), index);
        row.path = path;
        row.overview = Arc::default();
        row.seconds = 0.0;
        Ok(())
    }

    pub fn set_preview(&mut self, index: usize, overview: &[[f32; 3]], seconds: f64) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        row.seconds = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let count = BINS.min(overview.len());
        row.overview = (0..count)
            .map(|i| {
                let chunk = &overview[i * overview.len() / count..(i + 1) * overview.len() / count];
                let mut energy = [0.0; 3];
                for bin in chunk {
                    for (total, value) in energy.iter_mut().zip(bin) {
                        if value.is_finite() {
                            *total += value.clamp(0.0, 1.0).powi(2);
                        }
                    }
                }
                energy.map(|sum| (sum / chunk.len() as f32).sqrt())
            })
            .collect();
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        self.write_atomic(path)
            .map_err(|e| format!("Cannot save {}: {e}", path.display()))
    }

    fn write_atomic(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_added_extension(format!("{}.tmp", std::process::id()));
        let file = File::create_new(&temp)?;
        let result = (|| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer(&mut writer, self)?;
            writer.flush()?;
            writer.get_ref().sync_all()?;
            drop(writer);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

mod preview;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_shares_previews_and_index_until_edited() -> Result<(), String> {
        let mut lib = Library::open(None)?;
        let row = lib.add("original.wav".into());
        lib.set_preview(row, &[[0.5; 3]; BINS], 2.);
        let snapshot = lib.clone();
        let old = &snapshot.rows[row].path;
        assert_eq!(lib.add(old.clone()), row);
        assert!(Arc::ptr_eq(&lib.by_path, &snapshot.by_path));
        assert!(Arc::ptr_eq(
            &lib.rows[row].overview,
            &snapshot.rows[row].overview
        ));
        lib.relink(row, "moved.wav".into())?;
        assert_eq!(lib.index(old), None);
        assert_eq!(snapshot.index(old), Some(row));
        assert!(lib.rows[row].overview.is_empty());
        assert_eq!(snapshot.rows[row].overview[0], [0.5; 3]);
        Ok(())
    }

    #[test]
    fn preserves_rows_across_moves_and_restarts() {
        let root = std::env::temp_dir().join(format!("open-play-library-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("state/library.json");
        let old = root.join("original.wav");
        let moved = root.join("moved.wav");
        let other = root.join("other.wav");
        let mut library = Library::open(Some(file.clone())).unwrap();
        let first = library.add(old.clone());
        assert_eq!(library.add(old.clone()), first);
        assert_eq!(library.add(other.clone()), 1);
        let set = library.create_crate("Warm up").unwrap();
        library.toggle_member(set, first).unwrap();
        library.rename_crate(set, "Opening").unwrap();
        library.set_preview(first, &[[1.0; 3]], 1.0);
        library.save().unwrap();
        assert!(library.relink(first, other).is_err());
        assert_eq!(library.rows[first].path, old);
        library.relink(first, moved.clone()).unwrap();
        assert!(library.rows[first].overview.is_empty());
        assert_eq!(library.rows[first].seconds, 0.0);
        let mut bins = vec![[0.0; 3]; BINS * 2];
        bins[0][0] = 1.0;
        bins.last_mut().unwrap()[2] = 1.0;
        library.set_preview(first, &bins, 45.5);
        library.save().unwrap();

        let mut reopened = Library::open(Some(file.clone())).unwrap();
        assert_eq!(reopened.add(moved), first);
        assert_eq!(reopened.add(old), 2);
        assert_eq!(reopened.crates()[set].name, "Opening");
        assert_eq!(reopened.crates()[set].tracks, [first]);
        let row = &reopened.rows[first];
        assert_eq!(row.seconds, 45.5);
        assert_eq!(row.overview.len(), BINS);
        assert!((row.overview[0][0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.002);
        assert_eq!(row.overview[BINS - 1][2], row.overview[0][0]);

        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let prior = fs::read(&file).unwrap();
            reopened.add(root.join(std::ffi::OsStr::from_bytes(b"\xff.wav")));
            assert!(reopened.save().is_err());
            assert_eq!(fs::read(&file).unwrap(), prior);
            library.save().unwrap();
        }

        fs::write(&file, b"broken").unwrap();
        assert!(Library::open(Some(file.clone())).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"broken");
        fs::remove_dir_all(root).unwrap();
    }
}
