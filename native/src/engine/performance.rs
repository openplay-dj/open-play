use super::{Arc, Deck, Fade, Track};

impl Deck {
    pub fn jump_beats(&mut self, beats: i32) -> Result<(), String> {
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before jumping.")?;
        // Carry the fractional beat through grid segments with different tempos.
        let target = grid.frame_at(grid.beat_at(self.position) + f64::from(beats));
        self.move_to(target)
    }

    pub fn recall_hotcue(&mut self, seconds: f64) -> Result<(), String> {
        let track = self.track.as_ref().ok_or("Load a track first.")?;
        if track.rate == 0 {
            return Err("The track has no sample rate.".into());
        }
        self.move_to(seconds * f64::from(track.rate))?;
        // A saved timestamp can be off-grid. Preserve its exact position and
        // current speed instead of snapping to a master or implying a phase lock.
        self.leave();
        if !self.playing {
            self.toggle();
        }
        Ok(())
    }

    pub(super) fn move_to(&mut self, target: f64) -> Result<(), String> {
        if self.audition {
            return Err("Release the cue preview first.".into());
        }
        if !(0.0..self.frames()).contains(&target) {
            return Err("That position lies outside the track.".into());
        }
        if self.playing && self.position != target {
            if self.fade.is_some() {
                return Err("Wait for the current transition to finish.".into());
            }
            self.fade = Some(Fade::new(self.position, self.rate * (1. + self.bend)));
        }
        self.region = None;
        self.pending_in = None;
        self.position = target;
        Ok(())
    }

    pub fn unload(&mut self) -> Result<Option<Arc<Track>>, String> {
        if self.playing {
            return Err("Pause the deck before unloading.".into());
        }
        let retired = self.track.take();
        *self = Self {
            gain: self.gain,
            muted: self.muted,
            trim_db: self.trim_db,
            route: self.route,
            eq: self.eq,
            ..Self::default()
        };
        Ok(retired)
    }
}

#[cfg(test)]
#[test]
fn jump_preserves_sync_but_recall_launches_at_the_saved_timestamp() {
    use super::{Engine, tests::track};
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    e.decks[0].load(track(8000, 120., |_| [0.; 2]));
    e.decks[0].toggle();
    let audio = track(8000, 120., |i| [if i < 4000 { 0.5 } else { -0.5 }; 2]);
    let d = &mut e.decks[1];
    d.load(audio.clone());
    d.gain = 1.;
    d.toggle_loop().unwrap();
    e.sync(1).unwrap();
    e.decks[1].toggle();
    e.render(&mut [[0.; 2]; 777], 8000);
    let d = &mut e.decks[1];
    assert!(d.jump_beats(-1).is_err());
    assert!(d.loop_range().is_some());
    d.jump_beats(1).unwrap();
    assert!(d.loop_range().is_none());
    let mut out = [[0.; 2]; 41];
    e.render(&mut out, 8000);
    assert_eq!(out[0], [0.5; 2]);
    assert_eq!(out[40], [-0.5; 2]);
    let [a, b, ..] = &mut e.decks;
    assert!(b.synced && (b.position - a.position - 4000.).abs() < 1e-6);
    assert!(b.unload().is_err());
    b.pause();
    assert!(b.recall_hotcue(3.).is_err());
    assert!(!b.playing && b.synced);
    b.recall_hotcue(0.125).unwrap();
    e.render(&mut out, 8000);
    let d = &mut e.decks[1];
    assert!(d.playing && !d.synced);
    assert_eq!(d.position, 1041.);
    d.pause();
    d.eq[1] = -3.;
    let retired = d.unload().unwrap().unwrap();
    assert!(Arc::ptr_eq(&retired, &audio));
    assert!(d.track.is_none() && d.grid.is_none() && d.position == 0.);
    assert_eq!((d.gain, d.eq[1]), (1., -3.));
}
