use super::{Frame, Tap};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    #[default]
    Master,
    Mix,
}

#[derive(Default, Clone, Copy)]
pub struct Input {
    pub source: Source,
    pub db: f32,
}

impl Input {
    fn level(self) -> f32 {
        if self.db.is_finite() {
            10_f32.powf(self.db.clamp(-24., 12.) / 20.)
        } else {
            1.
        }
    }
}

impl Tap {
    pub fn pre_master(&self) -> bool {
        self.input.source == Source::Mix
    }
    pub fn configure(&mut self, input: Input) {
        self.input = input;
        self.gain = input.level();
        self.target = self.gain;
    }
    pub fn trim(&mut self, db: f32) {
        self.input.db = db;
        self.target = self.input.level();
        self.remaining = (self.rate / 200).max(1);
    }
    pub fn take_peak(&mut self) -> f32 {
        std::mem::take(&mut self.peak)
    }

    // Preserve the live main and headphone samples. Only scale the recorder's copy.
    pub fn capture(&mut self, frames: &[Frame], rate: u32) {
        let mut scratch = [[0.; 2]; 256];
        for block in frames.chunks(scratch.len()) {
            let data = &mut scratch[..block.len()];
            for (dst, src) in data.iter_mut().zip(block) {
                if self.remaining > 0 {
                    self.gain += (self.target - self.gain) / self.remaining as f32;
                    self.remaining -= 1;
                }
                *dst = src.map(|v| {
                    let sample = v * self.gain;
                    if !sample.is_finite() {
                        return 0.;
                    }
                    self.peak = self.peak.max(sample.abs());
                    sample.clamp(-1., 1.)
                });
            }
            self.publish(data, rate);
        }
    }
}
