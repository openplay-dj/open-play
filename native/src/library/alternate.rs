use super::{Library, Path};

impl Library {
    pub fn set_alternate(&mut self, index: usize, alternate: Option<usize>) -> Result<(), String> {
        let row = self.rows.get(index).ok_or("Missing library row.")?;
        if let Some(source) = alternate {
            self.check_alternate(index, source)?;
            // Adding a second hop is possible in either order.
            if self.rows.iter().any(|other| other.alternate == Some(index)) {
                return Err("Another track already uses this file as its alternate.".into());
            }
        }
        if row.alternate != alternate {
            self.edit_row(index).alternate = alternate;
        }
        Ok(())
    }

    pub fn alternate_path(&self, index: usize) -> Option<&Path> {
        let source = self.rows.get(index)?.alternate?;
        self.check_alternate(index, source).ok()
    }

    fn check_alternate(&self, index: usize, source: usize) -> Result<&Path, String> {
        let row = &self.rows[index];
        let other = self.rows.get(source).ok_or("Missing alternate track.")?;
        if index == source || other.alternate.is_some() {
            return Err("Choose a different track without its own alternate.".into());
        }
        if row.pcm_sha256.is_none() || row.pcm_sha256 != other.pcm_sha256 {
            return Err("Both tracks need matching audio fingerprints.".into());
        }
        if !row.marks_fit(other.seconds) {
            return Err("The alternate ends before a saved cue or loop.".into());
        }
        Ok(&other.path)
    }

    pub(super) fn validate_alternates(&self) -> Result<(), String> {
        for (index, row) in self.rows.iter().enumerate() {
            if let Some(source) = row.alternate {
                self.check_alternate(index, source)
                    .map_err(|e| format!("Invalid alternate for track {}. {e}", index + 1))?;
            }
        }
        Ok(())
    }
}

#[test]
fn alternate_survives_backup_but_a_forged_chain_cannot_reopen() -> Result<(), String> {
    let mut lib = Library::open(None)?;
    for name in ["original.wav", "copy.wav", "third.wav"] {
        let index = lib.add(name.into());
        let row = lib.edit_row(index);
        row.pcm_sha256 = Some([7; 32]);
        row.seconds = 60.;
    }
    lib.edit_row(0).cues[0] = Some(12.);
    lib.set_alternate(0, Some(1))?;
    assert!(lib.set_alternate(1, Some(2)).is_err());
    assert!(lib.set_alternate(2, Some(0)).is_err());

    let file = std::env::temp_dir().join(format!("open-play-alt-{}.json", std::process::id()));
    lib.export_backup(&file)?;
    let mut restored = Library::read_backup(&file)?;
    assert_eq!(restored.alternate_path(0), Some(lib.rows[1].path.as_path()));
    restored.set_alternate(0, None)?;
    assert_eq!(restored.alternate_path(0), None);
    assert_eq!(restored.rows[0].cues[0], Some(12.));

    lib.edit_row(1).alternate = Some(2);
    std::fs::write(&file, serde_json::to_vec(&lib).unwrap()).unwrap();
    let result = Library::open(Some(file.clone()));
    std::fs::remove_file(file).unwrap();
    assert!(result.unwrap_err().contains("Invalid alternate"));
    Ok(())
}
