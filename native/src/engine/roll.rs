use super::{Deck, Grid, LoopRegion};

#[cfg(test)]
mod boundaries;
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
        if !super::reverse::available(self.reverse, self.position, length)
            || first < 0.
            || end > length
            || end - first < (track.rate as f64 * 0.001).max(1.)
        {
            return Err("The selected roll extends outside this track.");
        }
        // Preserve a lead-in on either side of the snapped window.
        let beat = if self.reverse && at <= start {
            start + beats - (start - at).rem_euclid(beats)
        } else if !self.reverse && at >= start + beats {
            start + (at - start).rem_euclid(beats)
        } else {
            at
        };
        // A paused Roll is silent. Fade out an active slice now, and keep
        // its last sample out of the new hold's release path.
        if !self.playing && self.slicing() {
            self.end_roll();
        }
        let last = self.roll.cursor.as_ref().and_then(|c| c.last);
        if self.playing && beat != at {
            self.roll.seam = Some((last.unwrap_or(self.mixer.last_input), 0.));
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
        if let Some(last) = self.roll.cursor.take().and_then(|c| c.last) {
            self.roll.seam = Some((last, 0.));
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
        transport: Option<f64>,
    ) -> [f32; 2] {
        let input = match (&mut self.cursor, grid) {
            (Some(c), Some(g)) => {
                let frame = g.frame_at(c.beat);
                let start = LoopRegion::edge(g.frame_at(c.start), samples.len() as f64);
                // The pad follows the hidden clock in beats. Its local source
                // speed can differ after either cursor crosses a tempo marker.
                let step =
                    transport.map_or(step, |pos| step * (g.local_bpm(pos) / g.local_bpm(frame)));
                if c.reverse {
                    let at = (frame - 1.).max(start);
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
        let input = self.blend(input, pitch.rate);
        if let Some(c) = &mut self.cursor {
            c.last = Some(input);
        }
        input
    }

    fn blend(&mut self, mut input: [f32; 2], rate: u32) -> [f32; 2] {
        // Independent of transport fades: a roll seam must never block Sync.
        if let Some((old, mix)) = &mut self.seam {
            input = std::array::from_fn(|i| old[i] + (input[i] - old[i]) * *mix as f32);
            *mix += 1000. / rate as f64;
            if *mix >= 1. {
                self.seam = None;
            }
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
