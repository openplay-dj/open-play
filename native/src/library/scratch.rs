use super::Library;
use serde::{Deserialize, Serialize};

// Rows keep their index through relink. Cue numbers refer to the stored pad,
// independent of the current chronological display order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchSlot {
    pub row: Option<usize>,
    pub cue: Option<usize>,
    pub repeat: bool,
    pub key_lock: bool,
}

pub(super) fn empty(banks: &[[ScratchSlot; 8]; 4]) -> bool {
    banks.iter().flatten().all(|s| *s == ScratchSlot::default())
}

impl Library {
    pub(super) fn validate_scratch_banks(&self) -> Result<(), String> {
        for slot in self.scratch_banks.iter().flatten() {
            if slot.row.is_some_and(|row| row >= self.rows.len())
                || slot.cue.is_some_and(|cue| cue >= 8)
            {
                return Err("Invalid Scratch Bank track or cue.".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scratch_bank_round_trip_relink_and_restore_validate_references() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("openplay-banks-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("library.json");
        let backup = root.join("backup.json");
        let moved = root.join("new-location.wav");
        let mut library = Library::open(Some(file.clone()))?;
        library.add(root.join("first.wav"));
        let row = library.add(root.join("second.wav"));
        library.save()?;
        let original = fs::read(&file).unwrap();
        assert!(!String::from_utf8_lossy(&original).contains("scratch_banks"));
        let mut library = Library::open(Some(file.clone()))?;
        assert!(empty(&library.scratch_banks));
        let slot = ScratchSlot {
            row: Some(row),
            cue: Some(7),
            repeat: true,
            key_lock: true,
        };
        library.scratch_banks[3][7] = slot;
        library.relink(row, moved.clone())?;
        library.save()?;
        let library = Library::open(Some(file.clone()))?;
        assert_eq!(library.scratch_banks[3][7], slot);
        library.export_backup(&backup)?;
        let mut staged = Library::read_backup(&backup)?;
        let mut other = Library::open(None)?;
        other.add(root.join("unrelated.wav"));
        staged.install_backup(&other)?;
        let saved = staged.scratch_banks[3][7];
        assert_eq!(saved, slot);
        assert_eq!(staged.rows[saved.row.unwrap()].path, moved);
        assert!(!moved.exists());

        let data = fs::read(&backup).unwrap();
        for (field, invalid) in [("row", 2), ("cue", 8)] {
            let mut json: serde_json::Value = serde_json::from_slice(&data).unwrap();
            json["scratch_banks"][3][7][field] = invalid.into();
            fs::write(&backup, json.to_string()).unwrap();
            assert!(Library::read_backup(&backup).is_err());
            assert!(Library::open(Some(backup.clone())).is_err());
        }
        fs::remove_file(backup).unwrap();
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
        Ok(())
    }
}
