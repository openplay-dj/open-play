// One moving read head over the loaded stereo PCM, in original source frames.
// The deck clock runs underneath Slip. A normal drag instead takes over the clock.
use super::{Deck, Engine, render::read, reverse};

#[derive(Default)]
pub(super) struct Scratch {
    held: bool,
    slip: bool,
    cursor: f64,
    velocity: f64,
    idle: f64,
    // Source frame at the last controller tick and its velocity timeout.
    wheel: Option<(f64, f64)>,
    last: [f32; 2],
    from: [f32; 2],
    blend: f64,
    transitioning: bool,
}

impl Scratch {
    pub(super) fn manual(&self) -> bool {
        self.held && !self.slip
    }

    fn transition(&mut self) {
        self.from = self.last;
        self.blend = 0.;
        self.transitioning = true;
    }

    pub(super) fn sample(
        &mut self,
        backing: [f32; 2],
        pcm: &[[f32; 2]],
        scale: f64,
        hz: u32,
    ) -> [f32; 2] {
        let mut sample = backing;
        let mut reached_edge = false;
        if self.held {
            if self.velocity != 0. && self.idle >= self.wheel.map_or(0.120, |(_, limit)| limit) {
                if let Some((frame, _)) = self.wheel {
                    self.cursor = frame;
                }
                self.velocity = 0.;
                self.transition();
            }
            sample = if self.velocity == 0. {
                [0.; 2]
            } else {
                let x = read(pcm, self.cursor);
                self.cursor = (self.cursor + self.velocity * scale).clamp(0., pcm.len() as f64);
                self.idle += 1. / f64::from(hz);
                if self.cursor == 0. || self.cursor == pcm.len() as f64 {
                    self.velocity = 0.;
                    reached_edge = true;
                }
                x
            };
        }
        // Carry the 3 ms de-click across blocks. Updating a moving target starts
        // from the previous output, even during an interrupted direction change.
        if self.transitioning {
            let weight = self.blend as f32;
            sample = std::array::from_fn(|i| self.from[i] + weight * (sample[i] - self.from[i]));
            self.blend += 1. / (0.003 * f64::from(hz));
            self.transitioning = self.blend < 1.;
        }
        self.last = sample;
        if reached_edge {
            self.transition();
        }
        sample
    }
}

impl Deck {
    pub fn scratching(&self) -> bool {
        self.scratch.held
    }
    pub fn display_position(&self) -> f64 {
        if self.scratch.manual() {
            self.scratch.cursor
        } else {
            self.position
        }
    }

    pub(super) fn scratch_only(&self) -> bool {
        self.scratch.manual()
            || (!self.playing && (self.scratch.held || self.scratch.transitioning))
    }

    pub fn scratch_to(&mut self, seconds: f64, velocity: f64) {
        if !self.scratching() || !seconds.is_finite() || !velocity.is_finite() {
            return;
        }
        let Some(t) = &self.track else {
            return;
        };
        let pos = (seconds * t.rate as f64).clamp(0., t.samples.len() as f64);
        let head = &mut self.scratch;
        let velocity =
            if (pos == 0. && velocity < 0.) || (pos == t.samples.len() as f64 && velocity > 0.) {
                0.
            } else {
                velocity.clamp(-16., 16.)
            };
        if (head.cursor - pos).abs() > 1. || (velocity - head.velocity).abs() > 0.01 {
            head.transition();
        }
        head.idle = 0.;
        head.cursor = pos;
        head.velocity = velocity;
    }

    pub fn wheel_held(&self) -> bool {
        self.scratch.wheel.is_some()
    }

    pub fn move_wheel(&mut self, seconds: f64, velocity: f64, timeout: f64) {
        self.scratch_to(seconds, velocity);
        self.scratch.wheel = Some((self.scratch.cursor, timeout));
    }

    pub fn end_scratch(&mut self) {
        if !self.scratching() {
            return;
        }
        // Interpolation fills time between motion packets. On release the
        // physical angle, not an extrapolated read head, sets the needle.
        if let Some((frame, _)) = self.scratch.wheel.take() {
            self.scratch.cursor = frame;
        }
        if self.scratch.manual() {
            self.position = self.scratch.cursor;
            if self
                .region
                .is_some_and(|r| !(r.start..r.end).contains(&self.position))
            {
                self.region = None;
            }
            self.reader = Default::default();
            self.fade = None;
            if !reverse::available(self.reverse, self.position, self.frames()) {
                self.playing = false;
                self.armed = self.synced;
            }
        }
        self.scratch.held = false;
        self.scratch.velocity = 0.;
        self.scratch.transition();
    }
}

impl Engine {
    pub fn begin_scratch(&mut self, d: usize) -> Result<f64, &'static str> {
        let deck = self.decks.get(d).ok_or("Choose a deck.")?;
        let track = deck.track.as_ref().ok_or("Load a track first.")?;
        if track.rate == 0 || track.samples.is_empty() {
            return Err("Audio is not ready.");
        }
        if deck.scratching()
            || deck.audition
            || deck.rolling()
            || deck.overlay.active()
            || deck.slip_loop()
            || deck.bend != 0.
        {
            return Err("Release Cue, Roll, Slip playback or nudge before scratching.");
        }
        let seconds = deck.position / f64::from(track.rate);
        let deck = &mut self.decks[d];
        deck.natural_end = false;
        let head = &mut deck.scratch;
        head.held = true;
        head.slip = deck.slip;
        head.cursor = deck.position;
        head.velocity = 0.;
        head.transition();
        // A running follower can take the clock. With only paused peers, keep
        // this deck eligible to lead again from the manual phase on release.
        if head.manual() && self.master_deck == Some(d) {
            self.master_deck = None;
            deck.synced = true;
            deck.armed = false;
            self.transport_changed();
        }
        Ok(seconds)
    }
}

#[cfg(test)]
mod tests;
