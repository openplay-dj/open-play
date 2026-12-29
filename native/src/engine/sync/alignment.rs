use super::{Deck, Grid};

#[derive(Clone, Copy)]
pub(super) enum Alignment {
    Beat,
    Bar,
    Tempo,
}

impl Alignment {
    pub(super) fn for_master(deck: &Deck, bars: bool) -> Self {
        if !bars {
            Self::Beat
        } else if deck.bar_compatible() {
            Self::Bar
        } else {
            Self::Tempo
        }
    }
}

impl Deck {
    pub(crate) fn bar_compatible(&self) -> bool {
        self.region
            .is_none_or(|r| r.beats.is_some_and(|beats| beats >= 4. && beats % 4. == 0.))
    }

    // Match prototype/smart-sync-grid.js in source frames. Around a warp,
    // the closest candidate in time may be farther away in beat coordinates.
    pub(super) fn bar_target(&self, grid: &Grid, master_beat: f64) -> Result<f64, &'static str> {
        let (start, end) = self
            .region
            .map_or((0., self.frames()), |r| (r.start, r.end));
        let phase = master_beat.rem_euclid(4.);
        let bar_at = |frame| (grid.beat_at(frame) - phase) / 4.;
        let first = bar_at(start).ceil();
        let last = bar_at(end).ceil() - 1.;
        let bar = (bar_at(self.position) + 0.5).floor().max(first).min(last);
        let mut best = None;
        let mut distance = f64::INFINITY;
        for index in [bar, bar - 1., bar + 1.] {
            let frame = grid.frame_at(4. * index + phase);
            let delta = (frame - self.position).abs();
            if (start..end).contains(&frame) && delta < distance {
                best = Some(frame);
                distance = delta;
            }
        }
        best.ok_or("No matching bar in this track or loop.")
    }

    pub(super) fn beat_target(&self, grid: &Grid, master_beat: f64) -> Result<f64, &'static str> {
        let mut target = self.position;
        let beat = grid.beat_at(self.position);
        let nearest = master_beat + (beat - master_beat).round();
        // Preserve a snapped lead-in. At IN, sub-sample rounding must
        // not turn a deck already in phase into a jump to OUT.
        let candidate = grid.frame_at(nearest);
        if (candidate - self.position).abs() > 1e-5 {
            target = self
                .region
                .filter(|r| self.position >= r.start)
                .and_then(|r| r.align(grid, nearest))
                .unwrap_or(candidate);
        }
        if target < 0. {
            target = grid.frame_at(nearest + 1.);
        } else if target >= self.frames() {
            target = grid.frame_at(nearest - 1.);
        }
        if !(0.0..self.frames()).contains(&target) {
            return Err("No matching beat in this track.");
        }

        Ok(target)
    }
}
