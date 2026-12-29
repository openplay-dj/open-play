use super::{Cursor, Deck, LoopRegion, Roll};
use crate::engine::{Grid, pitch};

impl Deck {
    pub fn slicing(&self) -> bool {
        self.roll.cursor.as_ref().is_some_and(|c| c.slice)
    }

    pub(in crate::engine) fn slice_preview(&self) -> bool {
        self.slicing() || self.roll.seam.is_some()
    }

    pub fn begin_slice(&mut self, domain: u8, divisor: u8, pad: usize) -> Result<(), &'static str> {
        self.check_roll()?;
        if pad >= 8 || !matches!(divisor, 1 | 2 | 4 | 8) {
            return Err("Choose a Slicer pad and a valid slice length.");
        }
        let first = self.slice_start_beat(domain)?;
        let track = self.track.as_ref().ok_or("Load a track first.")?;
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before slicing.")?;
        let width = f64::from(domain) / 8.;
        let beat = first + pad as f64 * width;
        let length = self.frames();
        let edge = |b| LoopRegion::edge(grid.frame_at(b), length).clamp(0., length);
        let start = edge(beat);
        let end = edge(beat + width / f64::from(divisor));
        if end - start < (track.rate as f64 * 0.001).max(1.) {
            return Err("That slice lies outside the track.");
        }
        // Keep the source timeline and original loop alive even across pad changes.
        let last = self.roll.cursor.as_ref().and_then(|c| c.last);
        // A reverse cursor can be exactly on OUT. Fade from the frame actually
        // sent to the mixer, never a fresh read past the backing loop.
        let previous = last.unwrap_or(if self.playing {
            self.mixer.last_input
        } else {
            [0.; 2]
        });
        let start = grid.beat_at(start);
        let stop = grid.beat_at(end);
        self.roll.seam = Some((previous, 0.));
        self.roll.cursor = Some(Cursor {
            slice: true,
            reader: Default::default(),
            reverse: self.reverse,
            start,
            length: stop - start,
            beat: if self.reverse { stop } else { start },
            end_frame: end.ceil() as usize,
            last,
        });
        Ok(())
    }
}

impl Roll {
    // With no running transport, advance only the pad reader. The release
    // ramp still reaches silence without arming Play, Sync or Autoplay.
    pub(in crate::engine) fn preview(
        &mut self,
        samples: &[[f32; 2]],
        grid: Option<&Grid>,
        step: f64,
        pitch: pitch::Settings,
    ) -> [f32; 2] {
        if !self.cursor.as_ref().is_some_and(|c| c.slice) {
            return self.blend([0.; 2], pitch.rate);
        }
        let sample = self.sample([0.; 2], samples, grid, step, pitch, None);
        if let (Some(c), Some(grid)) = (&self.cursor, grid) {
            let frame = grid.frame_at(c.beat);
            let next = if c.reverse {
                frame - step
            } else {
                frame + step
            };
            self.advance_beats(grid.beat_at(next) - c.beat);
        }
        sample
    }
}

#[test]
fn slicer_rejoins_a_synced_loop_after_quantized_pad_changes() {
    use crate::engine::{Engine, tests::track};
    let mut engine = Engine::default();
    let a = &mut engine.decks[0];
    a.load(track(8000, 120., |_| [0.; 2]));
    a.toggle();
    let d = &mut engine.decks[3];
    d.load(track(8000, 120., |i| {
        [if (8000..9000).contains(&i) { 0.5 } else { -0.5 }; 2]
    }));
    d.auto_pad(2.).unwrap();
    d.toggle();
    engine.sync(3).unwrap();
    let d = &mut engine.decks[3];
    d.begin_slice(8, 2, 1).unwrap();
    d.begin_slice(8, 4, 2).unwrap();
    assert!(d.begin_slice(8, 4, 7).is_err());
    assert_eq!(d.roll_beats(), Some(0.25));
    let mut out = vec![[0.; 2]; 9100];
    engine.render(&mut out, 8000);
    assert!(out[10..].iter().all(|frame| frame[0] > 0.));
    assert_eq!(engine.master_deck, Some(0));
    assert_eq!(engine.decks[0].position, 9100.);
    let d = &mut engine.decks[3];
    assert!(d.synced && (d.position - 1100.).abs() < 1e-6);
    assert_eq!(d.loop_range(), Some((0., 8000.)));
    d.end_roll();
    engine.render(&mut out[..64], 8000);
    assert!(out[10..64].iter().all(|frame| frame[0] < 0.));
    assert!(engine.decks[3].synced && engine.decks[3].playing);
}

#[test]
fn slicer_reverse_entry_respects_out_and_rejoins_after_tempo_change() {
    use crate::engine::{Engine, tests::track};
    let mut engine = Engine {
        master: 1.,
        ..Engine::default()
    };
    let d = &mut engine.decks[3];
    d.load(track(8000, 120., |i| {
        [match i {
            5500..6000 => 0.25,
            8000 => 1., // OUT belongs to neither the backing loop nor the pad.
            _ => 0.,
        }; 2]
    }));
    d.gain = 1.;
    d.recall_loop(0.5, 1.).unwrap();
    engine.toggle_reverse(3).unwrap();
    let d = &mut engine.decks[3];
    d.toggle();
    assert_eq!(d.position, 8000.);
    d.begin_slice(8, 2, 1).unwrap();
    let mut out = vec![[0.; 2]; 2900];
    engine.render(&mut out[..64], 8000);
    assert_eq!(out[0], [0.; 2]);
    assert_eq!(out[63], [0.25; 2]);
    engine.set_rate(3, 1.5).unwrap();
    engine.render(&mut out, 8000);
    assert_eq!(out[2899], [0.25; 2]);
    let d = &mut engine.decks[3];
    assert_eq!(d.position, 7586.);
    assert_eq!(d.loop_range(), Some((4000., 8000.)));
    d.end_roll();
    engine.render(&mut out[..64], 8000);
    assert_eq!(out[63], [0.; 2]);
    assert_eq!(engine.decks[3].position, 7490.);

    // An unbounded forward read near OUT interpolates half the transient.
    engine.toggle_reverse(3).unwrap();
    engine.set_rate(3, 0.5).unwrap();
    engine.render(&mut out[..1019], 8000);
    assert_eq!(engine.decks[3].position, 7999.5);
    engine.decks[3].begin_slice(8, 2, 1).unwrap();
    engine.render(&mut out[..64], 8000);
    assert_eq!(out[0], [0.; 2]);
    assert_eq!(out[63], [0.; 2]);
}
