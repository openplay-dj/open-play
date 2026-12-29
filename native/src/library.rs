use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{self, Path, PathBuf};
use std::sync::Arc;

mod backup;
mod crates;
pub use crates::Crate;

const VERSION: u32 = 1;
const BINS: usize = 240;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pcm_sha256: Option<[u8; 32]>,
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
    pub loops: [Option<[f64; 2]>; 8],
    #[serde(skip)]
    pub previous_timing: Option<crate::studio::timing::Timing>,
    #[serde(default)]
    pub grid_locked: bool,
    #[serde(default)]
    pub timing: crate::studio::timing::Timing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    version: u32,
    pub rows: Vec<Arc<Row>>,
    #[serde(default)]
    pub instant_doubles: bool,
    #[serde(default)]
    pub division: crate::engine::Division,
    #[serde(default)]
    pub session: crate::studio::session::Session,
    #[serde(default)]
    pub mixer: crate::engine::MixerSettings,
    #[serde(default)]
    pub routes: [crate::engine::Route; 4],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    crates: Vec<Crate>,
    #[serde(skip)]
    file: Option<PathBuf>,
    #[serde(skip)]
    by_path: Arc<HashMap<PathBuf, usize>>,
}

impl Row {
    pub(crate) fn matches_preview(&self, overview: &[[f32; 3]]) -> bool {
        !self.overview.is_empty() && preview::matches(&self.overview, overview)
    }

    fn marks_fit(&self, duration: f64) -> bool {
        self.cues.iter().flatten().all(|t| *t <= duration + 1e-6)
            && self.loops.iter().flatten().all(|r| r[1] <= duration + 1e-6)
    }

    fn valid(&self) -> bool {
        self.path.is_absolute()
            && self.seconds.is_finite()
            && self.seconds >= 0.
            && self.timing.valid()
            && self
                .cues
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.)
            && self
                .loops
                .iter()
                .flatten()
                .all(|[a, b]| a.is_finite() && b.is_finite() && *a >= 0. && b - a >= 0.001 - 1e-10)
            && self.bpm.is_none_or(|v| (1.0..=999.).contains(&v))
    }
}

impl Library {
    pub fn open(file: Option<PathBuf>) -> Result<Self, String> {
        let mut library = Self {
            version: VERSION,
            rows: Vec::new(),
            instant_doubles: false,
            division: Default::default(),
            session: Default::default(),
            mixer: Default::default(),
            routes: Default::default(),
            crates: Vec::new(),
            file: None,
            by_path: Arc::default(),
        };
        if let Some(path) = &file {
            match File::open(path) {
                Ok(reader) => library = Self::decode(reader, path)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot open {}: {e}", path.display())),
            }
        }
        library.file = file;
        Ok(library)
    }

    fn decode(reader: File, path: &Path) -> Result<Self, String> {
        let mut library: Self = serde_json::from_reader(BufReader::new(reader))
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if library.version != VERSION {
            return Err(format!("Unsupported library version {}", library.version));
        }
        library.validate_crates()?;
        if !library.mixer.valid() {
            return Err("Invalid mixer settings".into());
        }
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
        self.rows.push(Arc::new(Row {
            path,
            pcm_sha256: None,
            overview: Arc::default(),
            seconds: 0.0,
            bpm: None,
            cues: [None; 8],
            loops: [None; 8],
            previous_timing: None,
            key: None,
            tags: Default::default(),
            grid_locked: false,
            timing: Default::default(),
        }));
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
        let row = self
            .rows
            .get_mut(index)
            .map(Arc::make_mut)
            .ok_or("Missing library row")?;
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
