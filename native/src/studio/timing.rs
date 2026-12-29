mod tempo;
use super::{Arc, Studio, Track};
use crate::grid::Grid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marker {
    // Source seconds before the global offset is applied.
    pub seconds: f64,
    pub bpm: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub fixed: Option<f64>,
    // Scale the detected pulse, preserving its drift until the first manual marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_scale: Option<f64>,
    pub anchor: f64,
    pub shift: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
}

const MAX_MARKERS: usize = 2048;
const MIN_SPACING: f64 = 0.02;

impl Timing {
    pub(crate) fn from_sections(sections: &[(f64, f64)]) -> Self {
        Self {
            fixed: Some(sections[0].1),
            detected_scale: None,
            anchor: sections[0].0,
            shift: 0.,
            markers: sections
                .iter()
                .skip(1)
                .map(|&(seconds, bpm)| Marker { seconds, bpm })
                .collect(),
        }
    }
    pub fn valid(&self) -> bool {
        self.fixed.is_none_or(|v| (30.0..=300.).contains(&v))
            && self
                .detected_scale
                .is_none_or(|scale| self.fixed.is_none() && [0.25, 0.5, 2., 4.].contains(&scale))
            && (0.0..=86400.).contains(&self.anchor)
            && self.shift.abs() <= 60.
            && self.markers.len() <= MAX_MARKERS
            && self.markers.iter().all(|m| {
                (0.0..=86400.).contains(&(m.seconds + self.shift)) && (30.0..=300.).contains(&m.bpm)
            })
            && self
                .markers
                .windows(2)
                .all(|m| m[1].seconds - m[0].seconds >= MIN_SPACING)
    }
    pub fn can_insert(&self, at: f64) -> bool {
        let seconds = at - self.shift;
        let index = self.markers.partition_point(|m| m.seconds < seconds);
        (0.0..=86400.).contains(&at)
            && self.markers.len() < MAX_MARKERS
            && (index == 0 || seconds - self.markers[index - 1].seconds >= MIN_SPACING)
            && self
                .markers
                .get(index)
                .is_none_or(|m| m.seconds - seconds >= MIN_SPACING)
    }

    pub fn with_marker(&self, at: f64, bpm: f64) -> Option<Self> {
        let seconds = at - self.shift;
        let index = self.markers.partition_point(|m| m.seconds < seconds);
        let mut next = self.clone();
        next.markers.insert(index, Marker { seconds, bpm });
        next.valid().then_some(next)
    }

    pub fn apply(&self, track: &Track) -> Option<Arc<Grid>> {
        let rate = track.rate as f64;
        let base = if let Some(bpm) = self.fixed {
            Arc::new(Grid::fixed(bpm, self.anchor * rate, track.rate)?)
        } else if let Some(scale) = self.detected_scale {
            Arc::new(track.grid.as_ref()?.scaled_pulse(scale)?)
        } else {
            track.grid.clone()?
        };
        if self.shift == 0. && self.markers.is_empty() {
            return Some(base);
        }
        let shifted = base.shifted(self.shift * rate);
        if self.markers.is_empty() {
            return Some(Arc::new(shifted));
        }
        // A relinked file may be shorter. Do not extend markers past its audio.
        let markers = self
            .markers
            .iter()
            .map(|m| ((m.seconds + self.shift) * rate, m.bpm))
            .take_while(|&(frame, _)| frame < track.samples.len() as f64);
        shifted.warped(markers).map(Arc::new)
    }
}

#[derive(PartialEq, Eq)]
enum GridEdit {
    Adjust,
    Replace,
    Undo,
}

impl Studio {
    pub fn timing_row(&self, d: usize) -> Option<usize> {
        let path = self.loaded[d].as_ref()?;
        self.library.index(path)
    }

    pub fn undo_grid(&mut self, d: usize) {
        if let Some(i) = self.timing_row(d)
            && let Some(previous) = self.library.rows[i].previous_timing.clone()
        {
            self.update_grid(d, previous, GridEdit::Undo);
        }
    }

    pub fn change_grid(&mut self, d: usize, timing: Timing) {
        self.update_grid(d, timing, GridEdit::Replace);
    }

    pub fn adjust_grid(&mut self, d: usize, timing: Timing) {
        self.update_grid(d, timing, GridEdit::Adjust);
    }

    fn update_grid(&mut self, d: usize, timing: Timing, edit: GridEdit) {
        let undo = edit == GridEdit::Undo;
        let Some(i) = self.timing_row(d) else {
            self.message = "Reload the relinked track before editing its grid.".into();
            return;
        };
        if self.library.rows[i].grid_locked {
            self.message = "Unlock this beat grid before editing.".into();
            return;
        }
        if !timing.valid() {
            self.message = "Check BPM, anchor or grid offset.".into();
            return;
        }
        let row = &self.library.rows[i];
        // Shifting a grid or adding a later marker does not extend the
        // source interval used to estimate its base tempo.
        let keep_window = edit == GridEdit::Adjust;
        if row.timing == timing && !undo && (keep_window || row.tempo_window_seconds.is_none()) {
            return;
        }
        let affected = self.loaded.each_ref().map(|p| p == &self.loaded[d]);
        let Some(tracks) = self.audio.edit(|e| {
            if e.decks.iter().zip(affected).any(|(deck, changed)| {
                changed && (deck.scratching() || deck.auditioning() || deck.pitch_audition())
            }) {
                return None;
            }
            Some(e.decks.each_ref().map(|deck| deck.track.clone()))
        }) else {
            self.message =
                "Release scratch, Cue or Pitch Play on all copies before editing the grid.".into();
            return;
        };
        let mut grids = std::array::from_fn::<_, 4, _>(|idx| {
            tracks[idx]
                .as_ref()
                .filter(|_| affected[idx])
                .and_then(|track| timing.apply(track))
        });
        if timing.detected_scale.is_some() && (0..4).any(|i| affected[i] && grids[i].is_none()) {
            self.message = "Cannot scale this detected grid within 30–300 BPM.".into();
            return;
        }
        if let Some(last) = timing.markers.last()
            && (0..4).any(|idx| {
                affected[idx]
                    && (grids[idx].is_none()
                        || tracks[idx].as_ref().is_none_or(|t| {
                            (last.seconds + timing.shift) * t.rate as f64 >= t.samples.len() as f64
                        }))
            })
        {
            self.message = "Keep warp markers inside every loaded copy of this track.".into();
            return;
        }
        if let Err(message) = self.audio.edit(|e| {
            e.install_grids(affected, &mut grids)?;
            for (i, changed) in affected.into_iter().enumerate() {
                if changed {
                    self.manual[i].refresh_span(&e.decks[i]);
                }
            }
            Ok::<_, &'static str>(())
        }) {
            self.message = message.into();
            return;
        }
        let row = self.library.edit_row(i);
        let bpm_changed = row.timing.base_bpm(row.bpm) != timing.base_bpm(row.bpm);
        let previous = std::mem::replace(&mut row.timing, timing);
        let prior_window = row.tempo_window_seconds.take();
        if undo {
            row.tempo_window_seconds = row.previous_tempo_window_seconds.take();
        } else {
            row.previous_tempo_window_seconds = prior_window;
            if keep_window {
                row.tempo_window_seconds = prior_window;
            }
        }
        row.batch_grid = false;
        row.previous_timing = (!undo).then_some(previous);
        self.message.clear();
        if bpm_changed {
            self.mark_row(i, false);
        } else {
            self.mark_settings_dirty();
        }
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_grid_and_shifted_markers_round_trip() -> Result<(), String> {
        let old = r#"{"fixed":120.0,"anchor":0.0,"shift":0.01}"#;
        let timing: Timing = serde_json::from_str(old).map_err(|e| e.to_string())?;
        assert!(timing.valid() && timing.markers.is_empty());
        let mut edit = timing
            .with_marker(12.01, 136.)
            .and_then(|t| t.with_marker(4.01, 110.))
            .ok_or("markers rejected")?;
        assert!(edit.with_marker(4.015, 122.).is_none());
        assert!(edit.with_marker(2., f64::NAN).is_none());
        edit.shift += 0.01;
        let bytes = serde_json::to_vec(&edit).map_err(|e| e.to_string())?;
        let saved: Timing = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        assert_eq!(saved, edit);
        assert_eq!(saved.markers[0].seconds + saved.shift, 4.02);
        assert_eq!(saved.markers[1].bpm, 136.);
        let track = Track {
            samples: vec![[0.; 2]; 14 * 8000],
            rate: 8000,
            overview: vec![],
            grid: None,
            detail: Default::default(),
            tags: Default::default(),
            key: None,
        };
        let grid = saved.apply(&track).ok_or("missing grid")?;
        for (sec, expected) in [(4.019, 120.), (4.021, 110.), (12.019, 110.), (12.021, 136.)] {
            assert!((grid.local_bpm(sec * 8000.) - expected).abs() < 1e-8);
        }
        let mut removed = saved;
        removed.markers.remove(0);
        let grid = removed.apply(&track).ok_or("missing grid after removal")?;
        assert_eq!(grid.local_bpm(5. * 8000.), 120.);
        assert!((grid.local_bpm(13. * 8000.) - 136.).abs() < 1e-8);
        Ok(())
    }
}
