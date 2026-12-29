use super::{Deck, Grid, LoopRegion, render::read};

mod slicer;

/// Only the audible read head repeats. Sync, the prior loop, and session
/// checkpoints all continue to observe the original transport.
#[derive(Default)]
pub(super) struct Roll {
    cursor: Option<Cursor>,
    pub(super) latched: Option<LoopRegion>,
    seam: Option<([f32; 2], f64)>,
}

struct Cursor {
    slice: bool,
    reader: super::pitch::Reader,
    reverse: bool,
    start: f64,
    length: f64,
    beat: f64,
    end_frame: usize,
    last: Option<[f32; 2]>,
}

impl Deck {
    fn check_roll(&self) -> Result<(), &'static str> {
        if self.scratching() {
            return Err("Release scratch before a roll.");
        }
        if self.roll.latched.is_some() {
            return Err("Exit the Slip loop first.");
        }
        if self.overlay.active() {
            return Err("Release Censor or Slip Reverse first.");
        }
        if self.audition {
            return Err("Release Cue before rolling.");
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn roll_beats(&self) -> Option<f64> {
        self.roll.cursor.as_ref().map(|c| c.length)
    }

    pub fn rolling(&self) -> bool {
        self.roll.cursor.is_some()
    }

    pub fn begin_roll(&mut self, beats: f64) -> Result<(), &'static str> {
        self.check_roll()?;
        if !(0.03125..=128.).contains(&beats) {
            return Err("Choose a roll between 1/32 and 128 beats.");
        }
        let track = self.track.as_ref().ok_or("Load a track first.")?;
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before rolling.")?;
        let at = self
            .roll
            .cursor
            .as_ref()
            .map_or_else(|| grid.beat_at(self.position), |c| c.beat);
        let start = if self.reverse {
            at.round() - beats
        } else {
            at.round()
        };
        let length = self.frames();
        let first = LoopRegion::edge(grid.frame_at(start), length);
        let end = LoopRegion::edge(grid.frame_at(start + beats), length);
        if !(0.0..length).contains(&self.position)
            || first < 0.
            || end > length
            || end - first < (track.rate as f64 * 0.001).max(1.)
        {
            return Err("The selected roll extends outside this track.");
        }
        // Preserve a lead-in on either side of the snapped window.
        let beat = if self.reverse && at <= start {
            start + beats
        } else if !self.reverse && at >= start + beats {
            start
        } else {
            at
        };
        let last = self.roll.cursor.as_ref().and_then(|c| c.last);
        if self.playing && beat != at {
            self.roll.seam = Some((
                last.unwrap_or_else(|| read(&track.samples, self.position)),
                0.,
            ));
        }
        self.roll.cursor = Some(Cursor {
            slice: false,
            reader: Default::default(),
            reverse: self.reverse,
            start,
            length: beats,
            beat,
            end_frame: end.ceil() as usize,
            last,
        });
        Ok(())
    }

    pub(super) fn loop_position(&self, grid: &Grid) -> f64 {
        self.roll
            .cursor
            .as_ref()
            .map_or(self.position, |c| grid.frame_at(c.beat))
    }

    // The loop button latches a temporary audible window. Its bounds respect
    // deck quantization, unlike the momentary pads' own beat-based snapping.
    pub(super) fn latch_loop(&mut self, region: LoopRegion) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        let first = grid.beat_at(region.start);
        let end = grid.beat_at(region.end);
        let at = grid.beat_at(self.loop_position(grid));
        let last = self.roll.cursor.as_ref().and_then(|c| c.last);
        self.roll.latched = Some(region);
        self.roll.cursor = Some(Cursor {
            slice: false,
            reader: Default::default(),
            reverse: self.reverse,
            start: first,
            length: end - first,
            beat: if self.reverse && at <= first { end } else { at },
            end_frame: region.end.ceil() as usize,
            last,
        });
    }

    pub fn end_roll(&mut self) {
        self.roll.latched = None;
        if let Some(cursor) = self.roll.cursor.take() {
            self.roll.seam = cursor.last.map(|last| (last, 0.));
        }
    }
}

impl Roll {
    pub(super) fn sample(
        &mut self,
        hidden: [f32; 2],
        samples: &[[f32; 2]],
        grid: Option<&Grid>,
        step: f64,
        pitch: super::pitch::Settings,
    ) -> [f32; 2] {
        let mut input = match (&mut self.cursor, grid) {
            (Some(c), Some(g)) => {
                let frame = g.frame_at(c.beat);
                let start = g.frame_at(c.start);
                if c.reverse {
                    let at = (frame - 1.).max(g.frame_at(c.start));
                    if frame > c.end_frame as f64 {
                        c.reader.sample(samples, at, start, -step, pitch)
                    } else {
                        c.reader
                            .sample(&samples[..c.end_frame], at, start, -step, pitch)
                    }
                } else {
                    c.reader.sample(
                        &samples[..c.end_frame],
                        frame.min((c.end_frame as f64).next_down()),
                        if frame >= start { start } else { 0. },
                        step,
                        pitch,
                    )
                }
            }
            _ => hidden,
        };
        // Independent of transport fades: a roll seam must never block Sync.
        if let Some((old, mix)) = &mut self.seam {
            input = std::array::from_fn(|i| old[i] + (input[i] - old[i]) * *mix as f32);
            *mix += 1000. / pitch.rate as f64;
            if *mix >= 1. {
                self.seam = None;
            }
        }
        if let Some(c) = &mut self.cursor {
            c.last = Some(input);
        }
        input
    }

    pub(super) fn advance(&mut self, grid: &Grid, from: f64, to: f64, region: Option<LoopRegion>) {
        let Some(c) = &mut self.cursor else { return };
        let mut delta = grid.beat_at(to) - grid.beat_at(from);
        if let Some(r) = region {
            if c.reverse && to > from {
                delta -= grid.beat_at(r.end) - grid.beat_at(r.start);
            } else if !c.reverse && to < from {
                delta += grid.beat_at(r.end) - grid.beat_at(r.start);
            }
        }
        self.advance_beats(delta);
    }

    fn advance_beats(&mut self, delta: f64) {
        let Some(c) = &mut self.cursor else { return };
        c.beat += delta;
        if c.reverse && c.beat <= c.start {
            c.beat = c.start + c.length - (c.start - c.beat).rem_euclid(c.length);
            self.seam = c.last.map(|last| (last, 0.));
        } else if !c.reverse && c.beat >= c.start + c.length {
            c.beat = c.start + (c.beat - c.start).rem_euclid(c.length);
            self.seam = c.last.map(|last| (last, 0.));
        }
    }
}

#[cfg(test)]
#[test]
fn release_rejoins_the_unrolled_transport_across_a_warp_and_prior_loop() {
    use super::{Arc, Engine, tests::track};
    let pair = || {
        let mut engine = Engine {
            master: 1.,
            ..Engine::default()
        };
        let a = &mut engine.decks[0];
        a.load(track(8000, 120., |i| {
            [if i < 1000 { 0.25 } else { -0.25 }, 0.]
        }));
        a.grid = a
            .grid
            .as_ref()
            .and_then(|g| g.warped([(4000., 125.)]))
            .map(Arc::new);
        a.toggle();
        let b = &mut engine.decks[1];
        b.load(track(16000, 120., |i| {
            [0., if i < 2000 { 0.5 } else { -0.5 }]
        }));
        b.set_loop_beats(2).unwrap();
        b.toggle_loop().unwrap();
        b.toggle();
        engine.sync(1).unwrap();
        engine
    };
    let (mut actual, mut reference) = (pair(), pair());
    for deck in &mut actual.decks[..2] {
        deck.begin_roll(0.25).unwrap();
        assert!(deck.begin_roll(128.).is_err() && deck.rolling());
    }
    let mut rolled = vec![[0.; 2]; 13_037];
    let mut plain = rolled.clone();
    actual.render(&mut rolled, 8000);
    reference.render(&mut plain, 8000);
    assert!(rolled.iter().all(|s| s[0] > 0. && s[1] > 0.));
    assert!(plain[13036].iter().all(|&x| x < 0.));
    assert_eq!(actual.master_deck, Some(0));
    assert!(actual.decks[1].synced);
    assert!((actual.decks[1].rate - 125. / 120.).abs() < 1e-7);
    assert_eq!(actual.decks[1].loop_range(), Some((0., 16000.)));
    for (a, b) in actual.decks[..2].iter_mut().zip(&reference.decks) {
        a.end_roll();
        assert!(!a.rolling());
        assert_eq!(a.position, b.position);
        assert_eq!(a.rate, b.rate);
    }
    actual.render(&mut rolled[..64], 8000);
    reference.render(&mut plain[..64], 8000);
    assert_eq!(rolled[0], rolled[13036]);
    assert_eq!(rolled[8..64], plain[8..64]);
}

#[cfg(test)]
#[test]
fn warped_roll_excludes_out_during_fractional_read() {
    use super::{Arc, Engine, tests::track};
    let mut engine = Engine {
        master: 1.,
        ..Engine::default()
    };
    let deck = &mut engine.decks[0];
    deck.load(track(
        8000,
        120.,
        |i| if i == 8180 { [1.; 2] } else { [0.; 2] },
    ));
    let grid = deck.grid.as_ref().unwrap().warped([(3860., 115.)]).unwrap();
    deck.grid = Some(Arc::new(grid));
    deck.gain = 1.;
    deck.toggle();
    deck.begin_roll(2.).unwrap();

    // Resampling at 2x reads frame 8179.5 just before the two-beat OUT.
    let mut out = vec![[0.; 2]; 16363];
    engine.render(&mut out, 16000);
    assert_eq!(out[16359], [0.; 2]);
    assert_eq!(engine.master_peak, 0.);
    assert_eq!(engine.decks[0].position, 8181.5);
}
