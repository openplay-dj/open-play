use super::{Crate, Library};
use crate::library::{Row, smart::Smart};

impl Crate {
    pub fn contains_track(&self, index: usize, row: &Row) -> bool {
        match &self.smart {
            Some(s) if s.live => s.matches(row),
            Some(_) => self.tracks.binary_search(&index).is_ok(),
            None => self.tracks.contains(&index),
        }
    }
}

impl Library {
    pub(super) fn manual_tracks(&mut self, index: usize) -> Result<&mut Vec<usize>, String> {
        let target = self.crates.get_mut(index).ok_or("Missing crate.")?;
        if target.smart.is_some() {
            return Err("Edit the rules to change smart crate membership.".into());
        }
        Ok(&mut target.tracks)
    }

    pub(super) fn matching_tracks(&self, smart: &Smart) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| smart.matches(row).then_some(i))
            .collect()
    }

    // Only frozen crates own a snapshot. Refresh from the entire library, even
    // when the DJ is looking at a search result or another crate.
    pub fn save_smart(
        &mut self,
        index: Option<usize>,
        name: &str,
        smart: Smart,
    ) -> Result<usize, String> {
        smart.validate()?;
        let name = self.unique_name(name, index)?;
        if let Some(i) = index
            && self.crates.get(i).and_then(|c| c.smart.as_ref()).is_none()
        {
            return Err("Reopen the smart crate to edit its rules.".into());
        }
        let tracks = if smart.live {
            Vec::new()
        } else {
            self.matching_tracks(&smart)
        };
        let i = match index {
            Some(i) => i,
            None => self.create_crate(&name)?,
        };
        let c = &mut self.crates[i];
        c.name = name;
        c.smart = Some(smart);
        c.tracks = tracks;
        Ok(i)
    }
}
