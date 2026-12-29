use super::{Arc, Studio, Track};
use crate::grid::Grid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub fixed: Option<f64>,
    pub anchor: f64,
    pub shift: f64,
}

impl Timing {
    pub fn valid(self) -> bool {
        self.fixed.is_none_or(|v| (30.0..=300.).contains(&v))
            && (0.0..=86400.).contains(&self.anchor)
            && self.shift.abs() <= 60.
    }
    pub fn apply(self, track: &Track) -> Option<Arc<Grid>> {
        let rate = track.rate as f64;
        let base = if let Some(bpm) = self.fixed {
            Arc::new(Grid::fixed(bpm, self.anchor * rate, track.rate)?)
        } else {
            track.grid.clone()?
        };
        Some(if self.shift == 0. {
            base
        } else {
            Arc::new(base.shifted(self.shift * rate))
        })
    }
}

impl Studio {
    pub fn timing_row(&self, d: usize) -> Option<usize> {
        let path = self.loaded[d].as_ref()?;
        self.library.rows.iter().position(|row| &row.path == path)
    }

    pub fn change_grid(&mut self, d: usize, timing: Timing) {
        let Some(i) = self.timing_row(d) else {
            self.message = "Reload the relinked track before editing its grid.".into();
            return;
        };
        if !timing.valid() {
            self.message = "Check BPM, anchor or grid offset.".into();
            return;
        }
        let tracks = self
            .audio
            .edit(|e| e.decks.each_ref().map(|deck| deck.track.clone()));
        let affected = self.loaded.each_ref().map(|p| p == &self.loaded[d]);
        let grids = std::array::from_fn::<_, 4, _>(|idx| {
            tracks[idx]
                .as_ref()
                .filter(|_| affected[idx])
                .and_then(|track| timing.apply(track))
        });
        self.audio.edit(|e| {
            for (idx, grid) in grids.into_iter().enumerate() {
                if affected[idx] {
                    e.decks[idx].grid = grid;
                }
            }
            let changed = e.master_deck.filter(|&m| affected[m]);
            if let Some(m) = changed {
                e.grid_changed(m);
            } else {
                for (idx, edit) in affected.into_iter().enumerate() {
                    if edit {
                        e.grid_changed(idx);
                    }
                }
            }
        });
        self.library.rows[i].timing = timing;
        self.dirty = true;
        self.save();
    }
}
