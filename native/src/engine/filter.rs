// Keep the two responses separate so a fast sweep across center can fade
// between modes without reinterpreting the outgoing filter's delay registers.
use super::monitor::Ramp;
use std::f64::consts::PI;

#[derive(Default)]
pub(super) struct Filter {
    rate: u32,
    value: f32,
    slew: f64,
    blend: Ramp<2>,
    low: Bank,
    high: Bank,
}

impl Filter {
    pub(super) fn prepare(&mut self, value: f32, rate: u32) {
        let value = if value.is_finite() {
            value.clamp(-1., 1.)
        } else {
            0.
        };
        if rate != self.rate {
            *self = Self {
                rate,
                ..Default::default()
            };
            if rate == 0 {
                return;
            }
            self.slew = -(-1. / (0.015 * f64::from(rate))).exp_m1();
            // If playback starts with an active filter, do not leak a dry attack.
        } else if self.value == value || rate == 0 {
            return;
        }
        self.value = value;
        let levels = if value < 0. {
            self.low
                .target(20_000. * 0.003_f64.powf(-f64::from(value)), rate);
            [1., 0.]
        } else if value > 0. {
            self.high
                .target(20. * 1000_f64.powf(f64::from(value)), rate);
            [0., 1.]
        } else {
            [0., 0.]
        };
        self.blend.target(levels, rate);
    }

    pub(super) fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let [lp, hp] = self.blend.next();
        let mut output = input;
        self.low.apply::<false>(input, &mut output, lp, self.slew);
        self.high.apply::<true>(input, &mut output, hp, self.slew);
        output
    }
}

#[derive(Default)]
struct Bank {
    angle: f64,
    target: f64,
    state: [[f64; 2]; 2],
}

impl Bank {
    fn target(&mut self, hz: f64, rate: u32) {
        self.target = PI * (hz / f64::from(rate)).min(0.49);
        if self.angle == 0. {
            self.angle = self.target;
        }
    }

    fn apply<const HIGH: bool>(
        &mut self,
        input: [f32; 2],
        output: &mut [f32; 2],
        gain: f32,
        slew: f64,
    ) {
        if gain == 0. {
            if self.angle != 0. {
                *self = Self::default();
            }
            return;
        }
        self.angle += (self.target - self.angle) * slew;
        // Padé [7/6] for tan(angle) on 0..0.49π. Frequency, rather than
        // its prewarped equivalent, follows the 15 ms automation time constant.
        let x = self.angle;
        let z = x * x;
        let g = x * (135135. + z * (-17325. + z * (378. - z)))
            / (135135. + z * (-62370. + z * (3150. - 28. * z)));
        // Inverse Q for the original low/high-pass default of 1 dB.
        const K: f64 = 0.891_250_938_133_745_6;
        let inv = 1. / (1. + g * (g + K));
        for (c, [s1, s2]) in self.state.iter_mut().enumerate() {
            let dry = f64::from(input[c]);
            if !dry.is_finite() {
                *s1 = 0.;
                *s2 = 0.;
                output[c] = 0.;
                continue;
            }
            let high = (dry - (g + K) * *s1 - *s2) * inv;
            let band = *s1 + g * high;
            let low = *s2 + g * band;
            *s1 = 2. * band - *s1;
            *s2 = 2. * low - *s2;
            let wet = if HIGH { high } else { low };
            output[c] += (f64::from(gain) * (wet - dry)) as f32;
        }
    }
}

#[cfg(test)]
mod tests;
