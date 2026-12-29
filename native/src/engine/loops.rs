use super::{Deck, Grid};

#[cfg(test)]
mod pads;
mod slicer;

pub(super) fn pad_length(beats: f64) -> bool {
    let ticks = beats * 32.;
    (1.0..=4096.).contains(&ticks) && ticks.fract() == 0. && (ticks as u32).is_power_of_two()
}

#[derive(Copy, Clone)]
pub(super) struct LoopRegion {
    pub start: f64,
    pub end: f64,
    pub beats: Option<f64>,
    pub slice: Option<(u8, f64)>,
}

impl LoopRegion {
    pub(super) fn tolerance(length: f64) -> f64 {
        4. * f64::EPSILON * length
    }

    // Converting beats or seconds to frames can put an integral OUT just
    // above its sample. ceil() would then expose the first excluded frame.
    pub(super) fn edge(frame: f64, length: f64) -> f64 {
        let nearest = frame.round();
        if (frame - nearest).abs() <= Self::tolerance(length) {
            nearest
        } else {
            frame
        }
    }

    // Wrap fractional overshoot as well as exact boundary hits.
    pub fn wrap(self, frame: f64) -> f64 {
        if frame >= self.end {
            self.start + (frame - self.end).rem_euclid(self.end - self.start)
        } else {
            frame
        }
    }

    pub fn align(self, grid: &Grid, beat: f64) -> Option<f64> {
        let first = grid.beat_at(self.start);
        Some(
            grid.frame_at(first + (beat - first).rem_euclid(self.beats?))
                .clamp(self.start, self.end.next_down()),
        )
    }
}

impl Deck {
    pub fn loop_range(&self) -> Option<(f64, f64)> {
        self.region.or(self.roll.latched).map(|r| (r.start, r.end))
    }

    pub fn active_beats(&self) -> Option<f64> {
        self.region.or(self.roll.latched)?.beats
    }

    pub fn auto_pad(&mut self, beats: f64) -> Result<(), String> {
        if !pad_length(beats) {
            return Err("Choose a loop pad from 1/32 to 128 beats.".into());
        }
        if self.active_beats() == Some(beats) {
            return self.toggle_loop();
        }
        self.check_loop_edit()?;
        self.install_loop(beats)?;
        // The toolbar remembers its last representable preset.
        if (1.0..=32.).contains(&beats) {
            self.loop_beats = beats as u8;
        }
        Ok(())
    }

    pub fn resize_loop(&mut self, double: bool) -> Result<(), String> {
        if self.manual_loop() {
            return Err("Exit the manual loop before changing beat size.".into());
        }
        let factor = if double { 2. } else { 0.5 };
        if let Some(size) = self.active_beats() {
            let next = size * factor;
            if pad_length(next) {
                self.auto_pad(next)?;
            }
            return Ok(());
        }
        let next = (f64::from(self.loop_beats) * factor).clamp(1., 32.);
        self.set_loop_beats(next as u8)
    }

    pub fn slip_loop(&self) -> bool {
        self.roll.latched.is_some()
    }

    pub fn toggle_loop(&mut self) -> Result<(), String> {
        if self.slip_loop() {
            self.end_roll();
            return Ok(());
        }
        self.check_loop_edit()?;
        if self.region.is_some() {
            self.region = None;
        } else {
            self.install_loop(f64::from(self.loop_beats))?;
        }
        Ok(())
    }

    fn check_loop_edit(&self) -> Result<(), &'static str> {
        if self.overlay.active() {
            return Err("Release Censor or Slip Reverse first.");
        }
        if self.rolling() && !self.slip_loop() {
            return Err("Release roll first.");
        }
        Ok(())
    }

    fn install_loop(&mut self, beats: f64) -> Result<(), &'static str> {
        let region = self.loop_at(beats)?;
        if self.slip_loop() || (self.region.is_none() && self.slip && self.playing) {
            self.latch_loop(region);
        } else {
            self.region = Some(region);
        }
        self.pending_in = None;
        Ok(())
    }

    pub fn set_loop_beats(&mut self, beats: u8) -> Result<(), String> {
        self.check_loop_edit()?;
        if !matches!(beats, 1 | 2 | 4 | 8 | 16 | 32) {
            return Err("Choose a loop of 1, 2, 4, 8, 16 or 32 beats.".into());
        }
        if self.loop_range().is_some() {
            self.install_loop(f64::from(beats))?;
        }
        self.loop_beats = beats;
        Ok(())
    }

    pub(super) fn loop_after_grid_edit(
        &self,
        master: bool,
    ) -> Result<Option<LoopRegion>, &'static str> {
        if let Some(domain) = self.slice_domain() {
            self.slice_region(domain, master).map(Some)
        } else if let Some(beats) = self.region.and_then(|r| r.beats) {
            self.loop_at(beats).map(Some)
        } else {
            Ok(self.region)
        }
    }

    fn loop_at(&self, beats: f64) -> Result<LoopRegion, &'static str> {
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before looping.")?;
        if self.scratching() {
            return Err("Release scratch first.");
        }
        if self.audition {
            return Err("Release cue preview before looping.");
        }
        // A short pad can fit several times between quantized marks. Keep
        // the subdivision under the playhead, or play up to a future IN.
        let length = self.frames();
        let mut position = self.loop_position(grid);
        // Reverse reads immediately before its cursor. At an existing loop's
        // subdivision edge, probe that side without moving the transport.
        if self.reverse && self.active_beats().is_some() {
            position -= LoopRegion::tolerance(length);
        }
        let anchor = self
            .region
            .or(self.roll.latched)
            .map_or_else(|| self.mark_position(), |r| r.start);
        let first = grid.beat_at(anchor);
        let elapsed = ((grid.beat_at(position) - first) / beats).floor();
        let start = if elapsed > 0. {
            grid.frame_at(first + elapsed * beats).max(0.)
        } else {
            anchor
        };
        let start = LoopRegion::edge(start, length);
        let end = LoopRegion::edge(grid.frame_at(grid.beat_at(start) + beats), length);
        if end - start < 1. || end > length || end <= position {
            return Err("Choose a shorter loop or move earlier in the track.");
        }
        Ok(LoopRegion {
            start,
            end,
            beats: Some(beats),
            slice: None,
        })
    }
}

#[cfg(test)]
#[test]
fn master_and_follower_loops_wrap_independently_and_exit_in_place() {
    use super::{Engine, tests::track};
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    e.decks[0].load(track(8000, 120., |i| {
        [
            if i < 2000 {
                0.25
            } else if i < 4000 {
                -0.25
            } else {
                1.
            },
            0.75,
        ]
    }));
    e.decks[1].load(track(16000, 125., |_| [0., 0.75]));
    for (i, d) in e.decks[..2].iter_mut().enumerate() {
        d.gain = 1.;
        d.set_loop_beats(i as u8 + 1).unwrap();
        d.toggle_loop().unwrap();
        d.toggle();
    }
    e.sync(1).unwrap();
    let mut out = vec![[0.; 2]; 12_037];
    e.render(&mut out, 8000);
    assert_eq!(e.master_peak, 1.5);
    // The summed right channel sets the linked gain for both sides.
    let left = 0.25 / 1.5;
    assert!(out.iter().all(|&[l, r]| l.abs() <= left && r == 1.));
    assert_eq!(out[4000], out[3999]);
    assert_eq!(out[4008], [left, 1.]);
    assert_eq!(e.decks[0].position, 37.);
    let d = &mut e.decks[1];
    assert!(d.synced && (d.rate - 0.96).abs() < 1e-8);
    assert!((d.position - 4037. * 1.92).abs() < 1e-6);
    d.set_loop_beats(1).unwrap();
    assert_eq!(d.loop_range(), Some((7680., 15360.)));
    assert!(d.set_loop_beats(32).is_err());
    let before = d.position;
    d.toggle_loop().unwrap();
    assert_eq!(d.position, before);
    e.render(&mut out[..4000], 8000);
    assert!((e.decks[1].position - before - 7680.).abs() < 1e-6);
    e.decks[0].cue_down();
    assert!(e.decks[0].loop_range().is_none());
}

#[cfg(test)]
#[test]
fn warped_loop_excludes_exact_out_sample_before_and_after_recall() {
    use super::{Engine, tests::track};
    use std::sync::Arc;
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    let deck = &mut e.decks[0];
    deck.load(track(
        8000,
        120.,
        |i| if i == 8180 { [1.; 2] } else { [0.; 2] },
    ));
    // At 120 BPM the first 3860 frames consume 0.965 beats.
    // The remaining 1.035 beats at 115 BPM take exactly 4320 frames.
    let grid = deck.grid.as_ref().unwrap().warped([(3860., 115.)]).unwrap();
    deck.grid = Some(Arc::new(grid));
    deck.gain = 1.;
    deck.set_loop_beats(2).unwrap();
    deck.toggle_loop().unwrap();
    let (start, end) = deck.loop_range().unwrap();
    for recall in [false, true] {
        let deck = &mut e.decks[0];
        if recall {
            deck.pause();
            deck.recall_loop(start / 8000., end / 8000.).unwrap();
        }
        deck.toggle();
        let mut out = vec![[0.; 2]; 8183];
        e.render(&mut out, 8000);
        assert_eq!(e.master_peak, 0., "recall={recall}, OUT={end:?}");
        assert_eq!(e.decks[0].position, 3.);
    }
}
