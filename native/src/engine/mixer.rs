#[derive(Default)]
pub(super) struct Mixer {
    low: [f32; 2],
    upper: [f32; 2],
    current: [f32; 5],
    target: [f32; 5],
    remaining: u32,
    ready: bool,
}

impl Mixer {
    pub fn prepare(&mut self, gain: f32, eq: [f32; 3], bus: f32, sample_rate: u32) {
        let [low, mid, high] = eq.map(|db| {
            let db = if db.is_finite() {
                db.clamp(-24., 12.)
            } else {
                0.
            };
            10_f32.powf(db / 20.)
        });
        let target = [gain, low, mid, high, bus];
        if !self.ready {
            self.current = target;
            self.target = target;
            self.ready = true;
        } else if self.target != target {
            self.target = target;
            self.remaining = (sample_rate / 200).max(1);
        }
    }

    pub fn mix(&mut self, input: [f32; 2], output: &mut [f32; 2], pole: [f32; 2], peak: &mut f32) {
        // One 5 ms ramp per stereo frame, carried across render calls.
        if self.remaining > 0 {
            for (value, target) in self.current.iter_mut().zip(self.target) {
                *value += (target - *value) / self.remaining as f32;
            }
            self.remaining -= 1;
        }
        let [gain, low, mid, high, bus] = self.current;
        for (i, x) in input.into_iter().enumerate() {
            self.low[i] += pole[0] * (x - self.low[i]);
            self.upper[i] += pole[1] * (x - self.upper[i]);
            // Complementary bands sum to the source exactly at neutral EQ.
            let y =
                gain * (mid * x + (low - mid) * self.low[i] + (high - mid) * (x - self.upper[i]));
            *peak = peak.max(y.abs());
            output[i] += bus * y;
        }
    }
}
