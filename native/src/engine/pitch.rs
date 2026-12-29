// A stereo waveform-similarity overlap-add reader. Only the source clock
// advances transport. Grains can move either way without moving beat markers.
mod align;
mod resample;
#[cfg(test)]
mod tests;
use super::{Deck, render::read};

pub(super) fn prepare() {
    resample::prepare();
}

impl Deck {
    pub fn set_pitch(&mut self, lock: bool, shift: i8) -> Result<(), &'static str> {
        if self.track.is_none() {
            return Err("Load a track before changing pitch.");
        }
        if !(-24..=24).contains(&shift) {
            return Err("Stay within two octaves of the original key.");
        }
        if self.audition {
            return Err("Release Cue first.");
        }
        self.apply_pitch(lock, shift);
        Ok(())
    }

    pub(super) fn apply_pitch(&mut self, lock: bool, shift: i8) {
        let ratio = 2f64.powf(f64::from(shift) / 12.);
        self.key_lock = lock;
        self.key_shift = shift;
        self.key_sync = false;
        self.pitch_ratio = ratio;
    }
}

#[derive(Clone, Copy)]
pub(super) struct Settings {
    pub(super) rate: u32,
    pub(super) scale: f64,
    pub(super) lock: bool,
    pub(super) ratio: f64,
}
impl Settings {
    pub fn new(deck: &Deck, rate: u32, scale: f64) -> Self {
        Self {
            rate,
            scale,
            lock: deck.key_lock,
            ratio: deck.pitch_ratio,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Head {
    at: f64,
    step: f64,
    filter: usize,
}
impl Head {
    fn next(&mut self, samples: &[[f32; 2]]) -> [f32; 2] {
        // Mirror the tail of a grain at a cue/loop edge. Holding the last
        // sample can turn a short pitched loop into a DC plateau.
        let end = (samples.len() - 1) as f64;
        let at = if end > 0. && !(0. ..=end).contains(&self.at) {
            end - (self.at.rem_euclid(end * 2.) - end).abs()
        } else {
            self.at
        };
        let out = resample::sample(samples, at, self.filter);
        self.at += self.step;
        out
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Reader {
    head: Head,
    previous: Head,
    remaining: u32,
    overlap: u32,
    age: u32,
    expected: f64,
    bounds: (usize, usize),
    dry: bool,
}

impl Reader {
    pub(super) fn sample(
        &mut self,
        samples: &[[f32; 2]],
        at: f64,
        start: f64,
        step: f64,
        cfg: Settings,
    ) -> [f32; 2] {
        let delta = if cfg.lock {
            cfg.scale.copysign(step)
        } else {
            step
        } * cfg.ratio;
        let dry = (delta - step).abs() < 1e-8;
        let lower = (start.ceil() as usize).min(samples.len().saturating_sub(1));
        if samples.is_empty() {
            return [0.; 2];
        }
        let bounds = (lower, samples.len());
        let data = &samples[lower..];
        let pos = (at - lower as f64).max(0.);
        let discontinuity = self.bounds != bounds
            || self.head.step.signum() != delta.signum()
            || (self.expected - at).abs() > step.abs().max(1.) * 2.;
        self.expected = at + step;
        self.bounds = bounds;
        if discontinuity {
            self.age = 0;
            self.remaining = 0;
        }
        // The original reader stays bit-identical when pitch follows tempo.
        if dry && (self.age == 0 || self.dry && self.remaining == 0) {
            self.head = Head {
                at: pos + step,
                step,
                filter: 0,
            };
            self.dry = true;
            self.age = 1;
            return read(samples, at);
        }
        let hop = (cfg.rate.saturating_mul(12) / 1000).max(1);
        let changed = self.dry != dry || (self.head.step - delta).abs() > delta.abs() * 1e-5;
        if self.age == 0 || changed || (!dry && self.age >= hop) {
            let mut target = pos;
            if self.age > 0 {
                self.previous = self.head;
                self.overlap = (cfg.rate.saturating_mul(4) / 1000).max(1);
                self.remaining = self.overlap;
                if !dry && !changed {
                    // Center the grain on its transport interval. Do not let
                    // alignment offsets accumulate from one grain to the next.
                    let desired = pos + (step - delta) * f64::from(hop) * 0.5;
                    target = align::choose(data, self.head.at, desired, delta, cfg);
                }
            }
            self.head = Head {
                at: target,
                step: delta,
                filter: if dry { 0 } else { resample::band(delta.abs()) },
            };
            self.age = 0;
            self.dry = dry;
        }
        self.age += 1;
        let fresh = self.head.next(data);
        if self.remaining == 0 {
            return fresh;
        }
        let old = self.previous.next(data);
        let ratio = 1. - self.remaining as f32 / self.overlap as f32;
        let blend = ratio * ratio * (3. - 2. * ratio);
        self.remaining -= 1;
        std::array::from_fn(|i| old[i] + (fresh[i] - old[i]) * blend)
    }
}
