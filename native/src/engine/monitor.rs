// Monitor paths are independent of channel faders, mute and master routing.
// Smooth new targets from the current sample, including interrupted moves.
use super::Engine;

#[derive(Default)]
pub(super) struct Ramp<const N: usize>
where
    [f32; N]: Default,
{
    now: [f32; N],
    goal: Option<[f32; N]>,
    left: u32,
}
impl<const N: usize> Ramp<N>
where
    [f32; N]: Default,
{
    pub(super) fn target(&mut self, gains: [f32; N], rate: u32) {
        match self.goal {
            Some(old) if old == gains => return,
            None => self.now = gains,
            _ => self.left = (rate / 100).max(1),
        }
        self.goal = Some(gains);
    }
    pub(super) fn next(&mut self) -> [f32; N] {
        if self.left > 0
            && let Some(target) = self.goal
        {
            for (out, x) in self.now.iter_mut().zip(target) {
                *out += (x - *out) / self.left as f32;
            }
            self.left -= 1;
        }
        self.now
    }
}

#[derive(Default)]
pub(super) struct Monitor {
    mono: Ramp<1>,
    blend: Ramp<4>,
    level: Ramp<1>,
}

fn unit(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0., 1.) } else { 0. }
}

fn volume_gain(v: f32) -> f32 {
    let v = unit(v);
    if v <= 0.1 {
        10. * v
    } else {
        10f32.powf((v - 0.1) / 0.9 * 0.6)
    }
}

impl Engine {
    pub(super) fn prepare_monitor(&mut self, rate: u32) {
        let main = if self.cue_master {
            1.
        } else {
            unit(self.cue_mix)
        };
        let mix = if self.cue_split && !self.cue_master {
            [0., 0., 1. - main, main]
        } else {
            [1. - main, main, 0., 0.]
        };
        self.monitor
            .mono
            .target([if self.mixer.mono { 1. } else { 0. }], rate);
        self.monitor.blend.target(mix, rate);
        self.monitor
            .level
            .target([volume_gain(self.cue_level)], rate);
    }
}
impl Monitor {
    pub(super) fn finish(&mut self, master: &mut [[f32; 2]], phones: &mut [[f32; 2]]) {
        // This is downstream of the stereo recording tap and independent of PFL.
        if self.mono.left != 0 || self.mono.now[0] != 0. {
            for frame in master.iter_mut() {
                let [amount] = self.mono.next();
                let average = (frame[0] + frame[1]) * 0.5;
                for x in frame {
                    *x = *x * (1. - amount) + average * amount;
                }
            }
        }
        for (out, main) in phones.iter_mut().zip(master) {
            let [cue, mix, left, right] = self.blend.next();
            let [level] = self.level.next();
            let split = [
                left * (out[0] + out[1]) * 0.5,
                right * (main[0] + main[1]) * 0.5,
            ];
            for i in 0..2 {
                let value = (out[i] * cue + main[i] * mix + split[i]) * level;
                out[i] = if value.is_finite() {
                    value.clamp(-1., 1.)
                } else {
                    0.
                };
            }
        }
    }
}

#[cfg(test)]
mod tests;
