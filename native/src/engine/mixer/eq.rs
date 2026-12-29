// The original mixer cascades a low shelf, a bell and a high shelf before
// splitting to headphones and the channel fader. Use state-variable sections
// so gain changes preserve each stereo pair's integrator history.
#[derive(Default)]
pub(super) struct Equalizer {
    rate: u32,
    slew: f64,
    bands: [Band; 3],
}

#[derive(Default)]
struct Band {
    state: [[f64; 2]; 2],
    tuning: Option<f64>,
    db: f64,
    target: f64,
    coefficients: Coefficients,
}

#[derive(Default)]
struct Coefficients {
    a1: f64,
    a2: f64,
    a3: f64,
    mix: [f64; 3],
}

#[derive(Clone, Copy)]
enum Shape {
    Low,
    Mid,
    High,
}
use Shape::*;

impl Equalizer {
    pub(super) fn prepare(&mut self, db: [f32; 3], rate: u32) {
        if rate != self.rate {
            self.rate = rate;
            self.slew = -(-1. / (0.015 * f64::from(rate))).exp_m1();
            for ((band, gain), (shape, hz)) in
                self.bands
                    .iter_mut()
                    .zip(db)
                    .zip([(Low, 250.), (Mid, 1000.), (High, 4000.)])
            {
                *band = Band {
                    db: gain.into(),
                    tuning: (2. * hz < f64::from(rate))
                        .then(|| (std::f64::consts::PI * hz / f64::from(rate)).tan()),
                    ..Default::default()
                };
                band.tune(shape);
            }
        }
        for (band, gain) in self.bands.iter_mut().zip(db) {
            band.target = gain.into();
        }
    }

    pub(super) fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let [low, mid, high] = &mut self.bands;
        let x = low.process(frame.map(f64::from), Low, self.slew);
        let x = mid.process(x, Mid, self.slew);
        high.process(x, High, self.slew).map(|v| v as f32)
    }
}

impl Band {
    fn tune(&mut self, shape: Shape) {
        let root = 10_f64.powf(self.db / 80.);
        let a = root * root;
        let gain = a * a;
        let Some(f) = self.tuning else {
            // At Nyquist the low shelf covers the full signal. The other
            // bands have no usable passband on a low-rate output.
            self.coefficients.mix = [if matches!(shape, Low) { gain } else { 1. }, 0., 0.];
            return;
        };
        let k = std::f64::consts::SQRT_2;
        let (g, damping, mix) = match shape {
            Low => (f / root, k, [1., k * (a - 1.), gain - 1.]),
            Mid => {
                let damping = 1. / (0.7 * a);
                (f, damping, [1., damping * (gain - 1.), 0.])
            }
            High => (f * root, k, [gain, k * (a - gain), 1. - gain]),
        };
        let a1 = 1. / (1. + g * (g + damping));
        let a2 = g * a1;
        self.coefficients = Coefficients {
            a1,
            a2,
            a3: g * a2,
            mix,
        };
    }

    fn process(&mut self, frame: [f64; 2], shape: Shape, slew: f64) -> [f64; 2] {
        let c = &self.coefficients;
        // Keep the filters warm at neutral so the first turn has no cold attack.
        let output = std::array::from_fn(|ch| {
            let [s1, s2] = self.state[ch];
            let x = frame[ch];
            let v3 = x - s2;
            let v1 = c.a1 * s1 + c.a2 * v3;
            let v2 = s2 + c.a2 * s1 + c.a3 * v3;
            self.state[ch] =
                [2. * v1 - s1, 2. * v2 - s2].map(|v| if v.abs() < 1e-30 { 0. } else { v });
            c.mix[0] * x + c.mix[1] * v1 + c.mix[2] * v2
        });
        // At the automation event itself the gain is still the previous value.
        if self.db != self.target {
            let delta = self.target - self.db;
            self.db = if delta.abs() < 1e-5 {
                self.target
            } else {
                self.db + delta * slew
            };
            self.tune(shape);
        }
        output
    }
}
