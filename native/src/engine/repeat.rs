use super::{Deck, LoopRegion};

impl Deck {
    // Repeat is a render boundary, never a posted Play command. A temporary
    // cue must return, and a DJ loop takes priority until it is released.
    pub(super) fn render_region(&self, linked: bool) -> Option<LoopRegion> {
        if self.region.is_some() || !self.repeat || self.audition {
            return self.region;
        }
        let end = self.frames();
        if end <= 0. {
            return None;
        }
        if !linked {
            return Some(LoopRegion {
                slice: None,
                start: 0.,
                end,
                beats: None,
            });
        }
        // Start at the first matching beat phase, not necessarily sample zero.
        // Both the master clock and the follower use this same beat distance.
        let grid = self.grid.as_ref()?;
        let last = grid.beat_at(end);
        let beats = (last - grid.beat_at(0.) + 1e-9).floor();
        let start = grid.frame_at(last - beats).max(0.);
        (beats >= 1. && start < end).then_some(LoopRegion {
            slice: None,
            start,
            end,
            beats: Some(beats),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::{Engine, tests::track};

    #[test]
    fn repeat_wraps_fractional_frames_and_never_queues_a_restart() {
        let mut e = Engine::default();
        let d = &mut e.decks[0];
        d.load(track(8000, 125., |_| [0.4; 2]));
        d.repeat = true;
        d.position = 23999.5;
        d.rate = 1.25;
        d.toggle();
        e.render(&mut [[0.; 2]; 2], 8000);
        assert_eq!(e.decks[0].position, 2.);
        e.decks[0].stop();
        let mut block = [[1.; 2]; 128];
        e.render(&mut block, 8000);
        assert_eq!(block, [[0.; 2]; 128]);
        let d = &mut e.decks[0];
        d.cue = 23999.;
        d.position = d.cue;
        d.cue_down();
        e.render(&mut block, 8000);
        let d = &mut e.decks[0];
        assert_eq!(d.position, d.cue);
        assert!(!d.playing);
        d.load(track(8000, 120., |_| [0.; 2]));
        assert!(!d.playing && !d.repeat);
    }

    #[test]
    fn repeat_sync_skips_only_the_partial_beat_and_preserves_other_decks() {
        let mut e = Engine::default();
        for d in &mut e.decks {
            d.load(track(8000, 125., |_| [0.1; 2]));
            d.toggle();
        }
        e.select_master(3).unwrap();
        e.sync(0).unwrap();
        for i in [0, 3] {
            e.decks[i].position = 23990.;
            e.decks[i].repeat = true;
        }
        // 6.25 beats long, so the wrapped phase is 0.25 = 960 frames.
        e.decks[1].repeat = true;
        e.decks[1].position = 23990.;
        e.decks[2].position = 23990.;
        e.render(&mut [[0.; 2]; 256], 8000);
        for i in [0, 3] {
            assert!((e.decks[i].position - 1206.).abs() < 1e-6);
            assert!(e.decks[i].playing);
        }
        assert!(e.decks[0].synced && e.master_deck == Some(3));
        assert_eq!(e.decks[1].position, 246.);
        assert!(!e.decks[2].playing);
    }
}
