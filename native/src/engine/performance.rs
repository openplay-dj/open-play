use super::{Arc, Deck, Fade, LoopRegion, Track, loops::pad_length};

impl super::Engine {
    pub fn jump_beats(&mut self, d: usize, beats: i32) -> Result<(), String> {
        self.jump_by(d, f64::from(beats), false)
    }

    pub fn jump_pad(&mut self, d: usize, beats: f64) -> Result<(), String> {
        if !pad_length(beats.abs()) {
            return Err("Choose a jump pad from 1/32 to 128 beats.".into());
        }
        self.jump_by(d, beats, true)
    }

    fn jump_by(&mut self, d: usize, beats: f64, shift_loop: bool) -> Result<(), String> {
        let deck = self.decks.get(d).ok_or("Choose a deck.")?;
        let grid = deck.grid.as_ref().ok_or("Set a beatgrid before jumping.")?;
        let shift = |at| grid.frame_at(grid.beat_at(at) + beats);
        let target = shift(deck.position);
        // Pad jumps carry both loop edges over local tempo changes. Validate
        // before move_to starts a fade and clears the old loop.
        let region = if let Some(r) = deck.region.filter(|_| shift_loop) {
            let length = deck.frames();
            let start = LoopRegion::edge(shift(r.start), length);
            let end = LoopRegion::edge(shift(r.end), length);
            let minimum = deck
                .track
                .as_ref()
                .map_or(1., |t| (t.rate as f64 * 0.001).max(1.));
            if start < 0. || end > length || end - start + LoopRegion::tolerance(length) < minimum {
                return Err("Beat Jump would move the loop outside its valid range.".into());
            }
            Some(LoopRegion {
                start,
                end,
                slice: r.slice.map(|(domain, first)| (domain, first + beats)),
                ..r
            })
        } else {
            None
        };
        let rate = self.rate_at_seek(d, target)?;
        self.decks[d].move_to(target)?;
        self.decks[d].region = region;
        self.decks[d].rate = rate;
        self.transport_changed();
        Ok(())
    }
}

impl Deck {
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
        if self.scratching() {
            return Err("Release scratch before moving.".into());
        }
        if self.overlay.active() {
            return Err("Release Censor or Slip Reverse first.".into());
        }
        if self.rolling() {
            return Err("Release roll first.".into());
        }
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
            self.fade = Some(Fade::leaving(self));
        }
        self.region = None;
        self.pending_in = None;
        self.natural_end = false;
        self.position = target;
        Ok(())
    }

    pub fn unload(&mut self) -> Result<Option<Arc<Track>>, String> {
        if self.playing {
            return Err("Pause the deck before unloading.".into());
        }
        let retired = self.track.take();
        *self = Self {
            key_lock: self.key_lock,
            quantize: self.quantize,
            division: self.division,
            gain: self.gain,
            muted: self.muted,
            headphone: self.headphone,
            trim_db: self.trim_db,
            route: self.route,
            eq: self.eq,
            filter: self.filter,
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
    assert!(e.jump_beats(1, -1).is_err());
    assert!(e.decks[1].loop_range().is_some());
    e.jump_beats(1, 1).unwrap();
    assert!(e.decks[1].loop_range().is_none());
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

impl super::Engine {
    /// Copy a single render instant. The mixer history, EQ and routing belong to
    /// the destination channel. Never re-seek a follower through Sync here.
    pub fn double(
        &mut self,
        source: usize,
        target: usize,
    ) -> Result<Option<Arc<Track>>, &'static str> {
        let [src, dest] = self
            .decks
            .get_disjoint_mut([source, target])
            .map_err(|_| "Choose another deck.")?;
        let track = src.track.as_ref().ok_or("Load the source track first.")?;
        if dest.playing {
            return Err("Pause the destination deck first.");
        }
        if src.overlay.active() || src.slip_loop() {
            return Err("Release Censor or exit Slip playback first.");
        }
        if src.scratching() || dest.scratching() {
            return Err("Release scratch before doubling.");
        }
        if src.audition || src.bend != 0. || src.fade.is_some() {
            return Err("Finish the cue, nudge or transition first.");
        }

        let retired = dest.track.take();
        dest.load(track.clone());
        dest.track_gain_db = src.track_gain_db;
        dest.grid = src.grid.clone();
        dest.position = src.position;
        dest.cue = src.cue;
        dest.rate = src.rate;
        dest.key_lock = src.key_lock;
        dest.key_shift = src.key_shift;
        dest.pitch_ratio = src.pitch_ratio;
        dest.reader = src.reader;
        dest.reverse = src.reverse;
        dest.repeat = src.repeat;
        if src.playing {
            dest.begin_playback();
        }
        dest.stopped = src.stopped;
        dest.loop_beats = src.loop_beats;
        dest.region = src.region;
        dest.pending_in = src.pending_in;
        dest.muted = true;
        dest.synced = src.synced || self.master_deck == Some(source);
        dest.armed = src.armed;
        self.transport_changed();
        Ok(retired)
    }
}
