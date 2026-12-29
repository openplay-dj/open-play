mod hierarchy;
pub use hierarchy::CrateSort;
mod rules;
use super::{Deserialize, Library, Serialize};
use std::collections::HashSet;

/// Library rows are append-only. Relinking changes the path in place, so a
/// crate retains its track references and the order the DJ chose.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crate {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    pub tracks: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<super::smart::Smart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct_only: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.trim() != name
        || name.chars().any(char::is_control)
        || name.chars().count() > 64
    {
        return Err("Enter a crate name with 1–64 characters.".into());
    }
    if name.eq_ignore_ascii_case("All tracks") {
        return Err("Choose another name. All tracks is the library.".into());
    }
    Ok(())
}

impl Library {
    pub(super) fn validate_crates(&self) -> Result<(), String> {
        if Crate::ordered(&self.crates, None, true).len() != self.crates.len() {
            return Err("Missing parent or cycle in crate hierarchy.".into());
        }
        let mut names = HashSet::new();
        for c in &self.crates {
            check_name(&c.name)?;
            if c.created
                .as_deref()
                .is_some_and(|date| !super::smart::valid_date(date))
            {
                return Err("Invalid crate creation date.".into());
            }
            if let Some(smart) = &c.smart {
                smart.validate()?;
                if (smart.live && !c.tracks.is_empty()) || !c.tracks.windows(2).all(|p| p[0] < p[1])
                {
                    return Err(format!("Invalid smart membership in {}", c.name));
                }
            }
            if !names.insert(c.name.to_lowercase()) {
                return Err(format!("Duplicate crate name {}", c.name));
            }
            let mut seen = HashSet::new();
            if c.tracks
                .iter()
                .any(|&i| i >= self.rows.len() || !seen.insert(i))
            {
                return Err(format!("Invalid or repeated track in crate {}", c.name));
            }
        }
        Ok(())
    }

    pub fn crates(&self) -> &[Crate] {
        &self.crates
    }

    fn unique_name(&self, name: &str, except: Option<usize>) -> Result<String, String> {
        let name = name.trim();
        check_name(name)?;
        let key = name.to_lowercase();
        if self
            .crates
            .iter()
            .enumerate()
            .any(|(i, c)| Some(i) != except && c.name.to_lowercase() == key)
        {
            return Err("A crate already has that name.".into());
        }
        Ok(name.into())
    }

    pub fn create_crate(&mut self, name: &str) -> Result<usize, String> {
        let name = self.unique_name(name, None)?;
        let index = self.crates.len();
        self.crates.push(Crate {
            name,
            created: Some(chrono::Local::now().date_naive().to_string()),
            tracks: Vec::new(),
            smart: None,
            parent: None,
            collapsed: false,
            direct_only: false,
            favorite: false,
            color: None,
        });
        Ok(index)
    }

    pub fn crate_from_folder(&mut self, name: &str, rows: Vec<usize>) -> Result<String, String> {
        let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
        let base = if cleaned.trim().is_empty() {
            "Imported"
        } else {
            cleaned.trim()
        };
        let names: HashSet<_> = self.crates.iter().map(|c| c.name.to_lowercase()).collect();
        for ordinal in 1..=names.len() + 2 {
            let suffix = if ordinal == 1 {
                String::new()
            } else {
                format!(" ({ordinal})")
            };
            let stem: String = base.chars().take(64 - suffix.len()).collect();
            let candidate = format!("{}{suffix}", stem.trim_end());
            if candidate.eq_ignore_ascii_case("All tracks")
                || names.contains(&candidate.to_lowercase())
            {
                continue;
            }
            let index = self.create_crate(&candidate)?;
            return self.append_tracks(index, rows);
        }
        Err("Choose a different crate name.".into())
    }

    pub fn append_tracks(&mut self, index: usize, rows: Vec<usize>) -> Result<String, String> {
        if rows.iter().any(|&row| row >= self.rows.len()) {
            return Err("Missing library track.".into());
        }
        let tracks = self.manual_tracks(index)?;
        let mut seen: HashSet<_> = tracks.iter().copied().collect();
        let before = tracks.len();
        tracks.extend(rows.into_iter().filter(|&row| seen.insert(row)));
        Ok(format!(
            "Added {} to {}",
            tracks.len() - before,
            self.crates[index].name
        ))
    }

    pub fn toggle_crate_favorite(&mut self, index: usize) -> Result<(), String> {
        let target = self.crates.get_mut(index).ok_or("Missing crate.")?;
        target.favorite = !target.favorite;
        Ok(())
    }

    pub fn set_crate_color(&mut self, index: usize, color: Option<[u8; 3]>) -> Result<(), String> {
        self.crates.get_mut(index).ok_or("Missing crate.")?.color = color;
        Ok(())
    }

    pub fn rename_crate(&mut self, index: usize, name: &str) -> Result<(), String> {
        let name = self.unique_name(name, Some(index))?;
        self.crates.get_mut(index).ok_or("Missing crate")?.name = name;
        Ok(())
    }

    pub fn move_crate_track(&mut self, index: usize, from: usize, to: usize) -> Result<(), String> {
        let tracks = self.manual_tracks(index)?;
        if from >= tracks.len() || to >= tracks.len() {
            return Err("Choose a track in this crate.".into());
        }
        let row = tracks.remove(from);
        tracks.insert(to, row);
        Ok(())
    }

    pub fn toggle_member(&mut self, index: usize, row: usize) -> Result<(), String> {
        if row >= self.rows.len() {
            return Err("Missing library row".into());
        }
        let tracks = self.manual_tracks(index)?;
        if let Some(position) = tracks.iter().position(|&i| i == row) {
            tracks.remove(position);
        } else {
            tracks.push(row);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crate_validation_and_removal_leave_library_rows_intact() {
        let mut lib = Library::open(None).unwrap();
        let row = lib.add("a.wav".into());
        let first = lib.create_crate("  Café ").unwrap();
        let second = lib.create_crate("Sunrise").unwrap();
        assert!(lib.rename_crate(second, "CAFÉ").is_err());
        assert!(lib.create_crate("  ").is_err());
        assert!(lib.create_crate("All tracks").is_err());
        assert!(lib.toggle_member(first, row + 1).is_err());
        lib.toggle_member(first, row).unwrap();
        lib.toggle_member(second, row).unwrap();
        lib.toggle_member(first, row).unwrap();
        assert!(lib.crates()[first].tracks.is_empty());
        assert_eq!(lib.crates()[second].tracks, [row]);
        assert_eq!(lib.add("a.wav".into()), row);
    }

    #[test]
    fn manual_order_survives_reopen_without_reordering_other_crates_or_rows() {
        let path =
            std::env::temp_dir().join(format!("open-play-order-{}.json", std::process::id()));
        assert!(!path.exists());
        let mut lib = Library::open(Some(path.clone())).unwrap();
        let a = lib.create_crate("A").unwrap();
        let b = lib.create_crate("B").unwrap();
        for name in ["one", "two", "three"] {
            let row = lib.add(name.into());
            lib.toggle_member(a, row).unwrap();
            lib.toggle_member(b, row).unwrap();
        }
        lib.move_crate_track(a, 2, 1).unwrap();
        lib.move_crate_track(a, 0, 1).unwrap();
        assert!(lib.move_crate_track(a, 2, 3).is_err());
        lib.save().unwrap();
        let mut reopened = Library::open(Some(path.clone())).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.crates()[a].tracks, [2, 0, 1]);
        assert_eq!(reopened.crates()[b].tracks, [0, 1, 2]);
        assert_eq!(reopened.add("three".into()), 2);
    }

    #[test]
    fn rejects_invalid_saved_memberships_and_accepts_legacy_library() {
        let path =
            std::env::temp_dir().join(format!("open-play-crates-{}.json", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        use std::io::Write;
        file.write_all(br#"{"version":1,"rows":[]}"#).unwrap();
        drop(file);
        let mut lib = Library::open(Some(path.clone())).unwrap();
        let row = lib.add("a.wav".into());
        let index = lib.create_crate("Warmup").unwrap();
        for tracks in [vec![row, row], vec![row + 1]] {
            lib.crates[index].tracks = tracks;
            let invalid = serde_json::to_vec(&lib).unwrap();
            std::fs::write(&path, &invalid).unwrap();
            assert!(Library::open(Some(path.clone())).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), invalid);
        }
        std::fs::remove_file(path).unwrap();
    }
}
