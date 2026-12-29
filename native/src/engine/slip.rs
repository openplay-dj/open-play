// Censor, Slip Reverse and Slip Pitch Play share one audible read head.
// The deck clock remains authoritative for Sync, loops, position and recovery.
use super::{Deck, LoopRegion, pitch};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Censor,
    Reverse,
    Pitch { reverse: bool },
}

struct Head {
    reader: pitch::Reader,
    kind: Kind,
    position: f64,
    region: Option<LoopRegion>,
    seam: Option<([f32; 2], f32)>,
}

#[derive(Default)]
pub(super) struct Overlay {
    head: Option<Head>,
    mix: f32,
    last: [f32; 2],
}

impl Overlay {
    pub(super) fn start_pitch(&mut self, target: f64, reverse: bool) {
        self.head = Some(Head {
            reader: Default::default(),
            kind: Kind::Pitch { reverse },
            position: target,
            region: None,
            seam: None,
        });
    }
    pub(super) fn end_pitch(&mut self) {
        if matches!(self.head.as_ref().map(|h| h.kind), Some(Kind::Pitch { .. })) {
            self.head = None;
        }
    }

    pub(super) fn sample(
        &mut self,
        dry: [f32; 2],
        samples: &[[f32; 2]],
        step: f64,
        pitch: pitch::Settings,
    ) -> [f32; 2] {
        if self.head.is_none() && self.mix == 0. {
            return dry;
        }
        let ramp = 1000. / pitch.rate as f32;
        if let Some(h) = &mut self.head {
            // No loop means no source before zero. Never wrap to the end of
            // the track, or resume the dry vocal while the button is held.
            self.last = if let Kind::Pitch { reverse: false } = h.kind {
                let left = samples.len() as f64 - h.position;
                if left > 0. {
                    let edge = (left * ramp as f64 / step.max(1e-8)).min(1.) as f32;
                    h.reader
                        .sample(samples, h.position, 0., step, pitch)
                        .map(|x| x * edge)
                } else {
                    [0.; 2]
                }
            } else if let Some(r) = h.region {
                if h.position <= r.start {
                    h.position = r.wrap_back(h.position);
                    h.seam = Some((self.last, 0.));
                }
                let mut value = h.reader.sample(
                    &samples[..r.end.ceil() as usize],
                    (h.position - 1.).max(r.start),
                    r.start,
                    -step,
                    pitch,
                );
                if let Some((old, mix)) = &mut h.seam {
                    value = std::array::from_fn(|i| old[i] + (value[i] - old[i]) * *mix);
                    *mix += ramp;
                    if *mix >= 1. {
                        h.seam = None;
                    }
                }
                value
            } else if h.position > 0. {
                let edge = (h.position * ramp as f64 / step.max(1e-8)).min(1.) as f32;
                h.reader
                    .sample(samples, (h.position - 1.).max(0.), 0., -step, pitch)
                    .map(|x| x * edge)
            } else {
                [0.; 2]
            };
            h.position += if h.kind == (Kind::Pitch { reverse: false }) {
                step
            } else {
                -step
            };
            self.mix = (self.mix + ramp).min(1.);
        } else {
            self.mix = (self.mix - ramp).max(0.);
        }
        if self.mix == 1. {
            self.last
        } else {
            std::array::from_fn(|i| dry[i] + (self.last[i] - dry[i]) * self.mix)
        }
    }

    pub(super) fn active(&self) -> bool {
        self.head.is_some()
    }
}

impl Deck {
    pub fn censoring(&self) -> bool {
        self.overlay
            .head
            .as_ref()
            .is_some_and(|h| h.kind == Kind::Censor)
    }
    pub fn slip_reverse(&self) -> bool {
        self.overlay
            .head
            .as_ref()
            .is_some_and(|h| h.kind == Kind::Reverse)
    }
    pub fn set_slip(&mut self, enabled: bool) {
        self.slip = enabled;
        if !enabled {
            self.overlay.end_pitch();
        }
        if !enabled && self.slip_loop() {
            self.end_roll();
        }
        if !enabled && self.slip_reverse() {
            self.overlay.head = None;
        }
    }
    pub fn begin_censor(&mut self) -> Result<(), &'static str> {
        if self.censoring() {
            return Ok(());
        }
        self.start_overlay(Kind::Censor)
    }
    pub fn end_censor(&mut self) {
        if self.censoring() {
            self.overlay.head = None;
        }
    }

    pub(super) fn slip_toggle(&mut self) -> Result<(), &'static str> {
        if self.slip_reverse() {
            self.overlay.head = None;
            Ok(())
        } else {
            self.start_overlay(Kind::Reverse)
        }
    }

    fn start_overlay(&mut self, kind: Kind) -> Result<(), &'static str> {
        if self.scratching() {
            return Err("Release scratch first.");
        }
        if !self.playing || self.audition || self.track.is_none() {
            return Err("Play the track and release Cue first.");
        }
        if self.reverse || self.overlay.active() || self.rolling() {
            return Err("Release Censor or Roll and turn Reverse off first.");
        }
        self.overlay.head = Some(Head {
            reader: Default::default(),
            kind,
            position: self.position,
            region: self.region,
            seam: None,
        });
        Ok(())
    }
}

#[cfg(test)]
impl Deck {
    pub(crate) fn pad_overlay_active(&self) -> bool {
        matches!(
            self.overlay.head.as_ref().map(|h| h.kind),
            Some(Kind::Pitch { .. })
        )
    }
}

#[cfg(test)]
mod tests;
