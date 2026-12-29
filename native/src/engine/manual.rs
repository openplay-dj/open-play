use super::{Deck, Fade, LoopRegion};

impl Deck {
    pub fn pending_loop_in(&self) -> Option<f64> {
        self.pending_in
    }

    pub fn manual_loop(&self) -> bool {
        self.region.is_some_and(|r| r.beats.is_none())
    }

    fn loop_rate(&self) -> Result<f64, &'static str> {
        if self.overlay.active() {
            return Err("Release Censor or Slip Reverse first.");
        }
        if self.rolling() {
            return Err("Release roll first.");
        }
        if self.scratching() {
            return Err("Release scratch first.");
        }
        if self.audition {
            return Err("Release cue preview before looping.");
        }
        self.track
            .as_ref()
            .filter(|t| t.rate > 0 && !t.samples.is_empty())
            .map(|t| f64::from(t.rate))
            .ok_or("Load a track before looping.")
    }

    pub fn loop_in(&mut self) -> Result<(), String> {
        let rate = self.loop_rate()?;
        let start = self.mark_position();
        self.validate_region(start, self.frames(), rate)?;
        self.region = None;
        self.pending_in = Some(start);
        Ok(())
    }

    pub fn loop_out(&mut self) -> Result<(), String> {
        let start = self.pending_in.ok_or("Set Loop In first.")?;
        let region = self.validate_region(start, self.mark_position(), self.loop_rate()?)?;
        self.set_manual_bounds(region)
    }

    pub fn enable_loop(&mut self, start_secs: f64, end_secs: f64) -> Result<(), String> {
        let rate = self.loop_rate()?;
        let region = self.validate_region(start_secs * rate, end_secs * rate, rate)?;
        self.set_manual_bounds(region)
    }

    // Setting bounds does not retrigger. Forward playback can approach IN
    // from before it, and an idle deck keeps its position until Play.
    fn set_manual_bounds(&mut self, region: LoopRegion) -> Result<(), String> {
        let target = if self.playing
            && (self.position >= region.end && !self.reverse
                || self.reverse && (self.position <= region.start || self.position > region.end))
        {
            region.start
        } else {
            self.position
        };
        self.activate_manual(region, target)
    }

    pub fn recall_loop(&mut self, start_secs: f64, end_secs: f64) -> Result<(), String> {
        let rate = self.loop_rate()?;
        let region = self.validate_region(start_secs * rate, end_secs * rate, rate)?;
        self.activate_manual(region, region.start)
    }

    pub fn adjust_loop(&mut self, start: bool, delta_secs: f64) -> Result<(), String> {
        let (left, right) = self.loop_range().ok_or("Enable a loop first.")?;
        let rate = self.loop_rate()?;
        let delta = delta_secs * rate;
        let (a, b) = if start {
            (left + delta, right)
        } else {
            (left, right + delta)
        };
        let region = self.validate_region(a, b, rate)?;
        if start
            && self.playing
            && !self.reverse
            && self.position >= left
            && self.position < region.start
        {
            return self.activate_manual(region, region.start);
        }
        self.set_manual_bounds(region)
    }

    pub fn jog_loop(&mut self, start: bool, ticks: i32) -> Result<(), String> {
        let (left, right) = self.loop_range().ok_or("Enable a loop first.")?;
        let rate = self.loop_rate()?;
        let gap = (rate * 0.001).max(1.);
        let delta = f64::from(ticks) * rate * 0.001;
        let (a, b) = if start {
            ((left + delta).clamp(0., (right - gap).max(0.)), right)
        } else {
            (
                left,
                (right + delta).clamp((left + gap).min(self.frames()), self.frames()),
            )
        };
        let region = self.validate_region(a, b, rate)?;
        self.set_manual_bounds(region)
    }

    fn validate_region(&self, start: f64, end: f64, rate: f64) -> Result<LoopRegion, &'static str> {
        let length = self.frames();
        let start = LoopRegion::edge(start, length);
        let end = LoopRegion::edge(end, length);
        if !(0.0..length).contains(&start) || !(0.0..=length).contains(&end) {
            return Err("Loop boundaries must be inside the track.");
        }
        if end - start + LoopRegion::tolerance(length) < (rate * 0.001).max(1.) {
            return Err("Loop Out must be at least 1 ms after Loop In.");
        }
        Ok(LoopRegion {
            slice: None,
            start,
            end,
            beats: None,
        })
    }

    fn activate_manual(&mut self, region: LoopRegion, target: f64) -> Result<(), String> {
        let at_out = self.playing && !self.reverse && self.position == region.end;
        if self.position != target {
            self.move_to(target)?;
        } else {
            // No seek is needed, including a paused cursor at the file end.
            self.natural_end = false;
            self.pending_in = None;
        }
        if at_out && let Some(track) = &self.track {
            // OUT is exclusive. The outgoing head must not play past it.
            self.fade = Some(Fade::from_out(&track.samples, region.end));
        }
        self.region = Some(region);
        self.leave();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::{Engine, tests::track};

    #[test]
    fn saved_out_excludes_the_transient_after_a_seconds_round_trip() {
        let mut e = Engine::default();
        let d = &mut e.decks[0];
        d.load(track(48000, 120., |i| {
            [if i == 96006 { 1. } else { 0. }; 2]
        }));
        d.recall_loop(0., 96006. / 48000.).unwrap();
        d.toggle();
        let mut audio = vec![[0.; 2]; 192013];
        e.render(&mut audio, 48000);
        assert!(audio.iter().all(|&s| s == [0.; 2]));
        assert_eq!(e.decks[0].position, 1.);
    }
    #[test]
    fn ungridded_in_out_edits_and_paused_recall_obey_exclusive_end() {
        let mut e = Engine {
            master: 1.,
            ..Engine::default()
        };
        let d = &mut e.decks[0];
        d.load(track(8000, 0., |i| {
            [if (6000..12000).contains(&i) { 0.2 } else { 1. }; 2]
        }));
        d.gain = 1.;
        d.seek(0.25);
        d.loop_in().unwrap();
        d.seek(0.1);
        assert!(d.loop_out().is_err());
        assert_eq!(d.pending_loop_in(), Some(6000.));
        d.seek(0.5);
        d.loop_out().unwrap();
        assert!(!d.playing && d.manual_loop() && d.pending_loop_in().is_none());
        d.toggle();
        let mut out = vec![[0.; 2]; 12321];
        e.render(&mut out, 8000);
        assert!(out.iter().all(|&f| f == [0.2; 2]));
        let d = &mut e.decks[0];
        assert_eq!(d.position, 6321.);
        d.adjust_loop(false, -0.001).unwrap();
        assert_eq!(d.position, 6321.);
        d.adjust_loop(true, 0.050).unwrap();
        assert!(d.playing && d.position == 6400.);
        d.pause();
        assert!(d.adjust_loop(false, -1.).is_err());
        assert!(d.recall_loop(f64::NAN, 2.).is_err());
        assert!(d.recall_loop(0.5, 0.5001).is_err());
        assert!(d.recall_loop(2., 3.001).is_err());
        assert_eq!(d.loop_range(), Some((6400., 11992.)));
        d.recall_loop(2., 3_f64.next_up()).unwrap();
        assert_eq!(d.loop_range(), Some((16000., 24000.)));
        assert!(!d.playing && d.position == 16000.);
        d.toggle_loop().unwrap();
        assert_eq!(d.position, 16000.);
        d.loop_in().unwrap();
        d.load(track(8000, 120., |_| [0.; 2]));
        assert!(d.loop_out().is_err());
        d.cue_down();
        assert!(d.recall_loop(1., 2.).is_err());
        d.cue_up();
        assert!(!d.playing && d.position == 0.);
    }

    #[test]
    fn free_time_out_releases_master_and_survives_grid_edits() {
        let mut e = Engine::default();
        for d in &mut e.decks[..2] {
            d.load(track(8000, 120., |i| [if i >= 101 { 1. } else { 0. }; 2]));
            d.toggle();
        }
        e.decks[1].muted = true;
        e.sync(1).unwrap();
        e.decks[0].quantize = false;
        e.decks[0].loop_in().unwrap();
        let mut out = [[0.; 2]; 101];
        e.render(&mut out, 8000);
        e.decks[0].loop_out().unwrap();
        e.render(&mut out, 8000);
        assert!(out.iter().all(|&f| f == [0.; 2]));
        assert_eq!(e.master_deck, Some(1));
        assert!(!e.decks[0].synced && e.sync(0).is_err());
        e.grids_changed([true, false, false, false]);
        assert_eq!(e.decks[0].loop_range(), Some((0., 101.)));
        e.decks[0].stop();
        assert!(!e.decks[0].manual_loop());
    }
}

#[cfg(test)]
mod behavior;
