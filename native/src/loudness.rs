//! Offline stereo loudness and sample peak, matching prototype/loudness.js.
//! The decoder has already duplicated any mono source into both channels.
//! K-weighting coefficients adapted from libebur128 v1.2.6, MIT,
//! Copyright (c) 2011 Jan Kokemüller. See prototype/vendor/libebur128/
//! COPYING and PROVENANCE.md for the full license and upstream revision.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    /// None for audio shorter than one block or below the absolute gate.
    pub lufs: Option<f64>,
    /// Unweighted sample amplitude before any gain. Can exceed unity.
    pub peak: f32,
}

impl Level {
    pub fn valid(&self) -> bool {
        self.peak.is_finite()
            && self.peak >= 0.
            && self.lufs.is_none_or(|value| {
                // Allow headroom above the sample peak for stereo summation
                // and K-weighting, even for a full-scale high frequency tone.
                self.peak > 0.
                    && value.is_finite()
                    && value >= -70.000_001
                    && value <= 20. * f64::from(self.peak).log10() + 10.
            })
    }
}

struct Stage {
    b: [f64; 3],
    a: [f64; 2],
    state: [[f64; 2]; 2],
}

impl Stage {
    fn new(rate: f64, hz: f64, q: f64, shelf: bool) -> Self {
        let k = (PI * hz / rate).tan();
        let denominator = 1. + k / q + k * k;
        let b = if shelf {
            let high = 10_f64.powf(3.999_843_853_973_347 / 20.);
            let mid = high.powf(0.499_666_774_154_541_6);
            [
                (high + mid * k / q + k * k) / denominator,
                2. * (k * k - high) / denominator,
                (high - mid * k / q + k * k) / denominator,
            ]
        } else {
            [1., -2., 1.]
        };
        Self {
            b,
            a: [
                2. * (k * k - 1.) / denominator,
                (1. - k / q + k * k) / denominator,
            ],
            state: [[0.; 2]; 2],
        }
    }

    fn filter(&mut self, channel: usize, input: f64) -> f64 {
        let state = &mut self.state[channel];
        let output = self.b[0] * input + state[0];
        state[0] = self.b[1] * input - self.a[0] * output + state[1];
        state[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

pub fn measure(samples: &[[f32; 2]], rate: u32) -> Option<Level> {
    if !(8000..=384_000).contains(&rate) {
        return None;
    }
    let hop = ((rate + 5) / 10) as usize;
    let mut shelf = Stage::new(
        rate.into(),
        1_681.974_450_955_533,
        0.707_175_236_955_419_6,
        true,
    );
    let mut high_pass = Stage::new(
        rate.into(),
        38.135_470_876_024_44,
        0.500_327_037_323_877_3,
        false,
    );
    let mut peak = 0_f32;
    let mut history = [0_f64; 4];
    let mut blocks = Vec::with_capacity(samples.len() / hop);
    let absolute = 10_f64.powf((-70. + 0.691) / 10.);
    // Four consecutive 100 ms hop sums give one 400 ms block with 75% overlap.
    // Keep filter state across hops and include the trailing partial hop in peak.
    for (i, chunk) in samples.chunks(hop).enumerate() {
        let mut energy = 0.;
        for frame in chunk {
            for (channel, &sample) in frame.iter().enumerate() {
                if !sample.is_finite() {
                    return None;
                }
                peak = peak.max(sample.abs());
                let x = shelf.filter(channel, sample.into());
                let y = high_pass.filter(channel, x);
                energy += y * y;
            }
        }
        history[i % 4] = energy;
        if i >= 3 && chunk.len() == hop {
            let average = history.iter().sum::<f64>() / (4 * hop) as f64;
            if average >= absolute {
                blocks.push(average);
            }
        }
    }
    let lufs = if blocks.is_empty() {
        None
    } else {
        let relative = 0.1 * blocks.iter().sum::<f64>() / blocks.len() as f64;
        blocks.retain(|&power| power >= relative);
        let mean = blocks.iter().sum::<f64>() / blocks.len() as f64;
        Some(-0.691 + 10. * mean.log10())
    };
    let level = Level { lufs, peak };
    level.valid().then_some(level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_matches_original_gated_stereo_and_duplicated_mono() {
        // Reference values from integratedLoudness in prototype/loudness.js.
        // Of 27 blocks, 20 pass the absolute gate and 10 pass both gates.
        for (rate, expected) in [
            (8_000, -20.789050184455633),
            (44_100, -20.79925135659114),
            (48_000, -20.802009606545983),
        ] {
            let mut frames = (0..3 * rate)
                .map(|i| {
                    let gain = match i / rate {
                        0 => 0.125,
                        1 => 0.001,
                        _ => 0.,
                    };
                    let phase = 2. * PI * 1000. * i as f64 / rate as f64;
                    let x = (gain * phase.sin()) as f32;
                    [x, -0.5 * x]
                })
                .collect::<Vec<_>>();
            frames.push([0., -1.25]);
            let level = measure(&frames, rate).unwrap();
            assert!((level.lufs.unwrap() - expected).abs() < 1e-7);
            assert_eq!(level.peak, 1.25);
            if rate == 48_000 {
                frames.truncate(rate as usize);
                for frame in &mut frames {
                    frame[1] = frame[0];
                }
                let stereo = measure(&frames, rate).unwrap().lufs.unwrap();
                assert!((stereo + 18.05513824095591).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn loudness_distinguishes_unmeasurable_and_invalid_levels() {
        assert_eq!(
            measure(&[[0.; 2]; 3200], 8000),
            Some(Level {
                lufs: None,
                peak: 0.
            })
        );
        assert_eq!(
            measure(&[[0.25, 0.]], 48000),
            Some(Level {
                lufs: None,
                peak: 0.25
            })
        );
        assert!(measure(&[[0., f32::NAN]], 48000).is_none());
        assert!(measure(&[[1., 1.]], 7999).is_none());
        assert!(measure(&[], u32::MAX).is_none());
        for (lufs, peak) in [
            (None, -1.),
            (None, f32::INFINITY),
            (Some(f64::NAN), 1.),
            (Some(-71.), 0.5),
            (Some(-14.), 0.),
            (Some(90.), 1.),
        ] {
            assert!(!Level { lufs, peak }.valid());
        }
    }
}
