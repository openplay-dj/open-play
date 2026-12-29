//! Offline major/minor estimate. Use the prototype's Krumhansl profiles
//! (see docs/research/AUDIO_ANALYSIS_EVALUATION.md), with sharp spellings.
mod harmonic;
mod sustained;
pub(crate) use harmonic::{Key, shifted};
use std::f64::consts::TAU;

const N: usize = 4096;
const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const MAJOR: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

#[derive(Clone, Copy, Debug)]
pub enum Rejection {
    Insufficient,
    Sparse { supported: usize, total: usize },
    Ambiguous { score: f64, gap: f64 },
}
impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Insufficient => write!(f, "too little pitch information"),
            Self::Sparse { supported, total } => {
                write!(f, "only {supported}/{total} tonal windows")
            }
            Self::Ambiguous { score, gap } => {
                write!(f, "ambiguous key (score {score:.2}, gap {gap:.3})")
            }
        }
    }
}

/// Sample the full recording. Only sparse results trigger the bounded harmonic pass.
pub fn estimate(samples: &[[f32; 2]], rate: u32) -> Result<String, Rejection> {
    if !(8000..=384000).contains(&rate) || samples.len() < 2 * rate as usize {
        return Err(Rejection::Insufficient);
    }
    let stride = (rate / 8000) as usize;
    let width = N * stride;
    let count = (2 * samples.len() / width).min(96);
    let bin_hz = rate as f64 / width as f64;
    let hann: Vec<_> = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / N as f64).cos())
        .collect();
    let mut spectrum = vec![[0.; 2]; N];
    let mut at = |start: usize| {
        for (k, block) in samples[start..start + width]
            .chunks_exact(stride)
            .enumerate()
        {
            let mut sum = [0.; 2];
            for frame in block {
                sum[0] += frame[0] as f64;
                sum[1] += frame[1] as f64;
            }
            spectrum[k] = sum.map(|v| v * hann[k] / stride as f64);
        }
        fft(&mut spectrum);
        magnitudes(&spectrum)
    };
    let span = samples.len() - width;
    let direct = vote(count, bin_hz, |i| at(i * span / (count - 1)));
    if !matches!(direct, Err(Rejection::Sparse { .. })) {
        return direct;
    }
    let count = count.min(48);
    let hop = width / 4;
    vote(count, bin_hz, |i| {
        let start = i * (span - 2 * hop) / (count - 1);
        sustained::separate(&at(start), &at(start + hop), &at(start + 2 * hop))
    })
}

type Magnitudes = [f64; N / 2];

fn vote(
    count: usize,
    bin_hz: f64,
    mut window: impl FnMut(usize) -> Magnitudes,
) -> Result<String, Rejection> {
    let mut chroma = [0.; 12];
    let mut supported = 0;
    for i in 0..count {
        if let Some(pitches) = pitch_classes(&window(i), bin_hz) {
            for (dest, weight) in chroma.iter_mut().zip(pitches) {
                *dest += weight;
            }
            supported += 1;
        }
    }
    if supported < count.div_ceil(5).max(3) {
        return Err(Rejection::Sparse {
            supported,
            total: count,
        });
    }
    classify(chroma)
}

// Pack the stereo channels into the real and imaginary inputs of one radix-2 transform.
fn fft(data: &mut [[f64; 2]]) {
    for i in 1..N {
        let j = i.reverse_bits() >> (usize::BITS - N.ilog2());
        if i < j {
            data.swap(i, j);
        }
    }
    for stage in 1..=N.ilog2() {
        let size = 1 << stage;
        let (sin, cos) = (-TAU / size as f64).sin_cos();
        for pair in data.chunks_exact_mut(size) {
            let (left, right) = pair.split_at_mut(size / 2);
            let (mut wr, mut wi) = (1., 0.);
            for (a, b) in left.iter_mut().zip(right) {
                let x = b[0] * wr - b[1] * wi;
                let y = b[0] * wi + b[1] * wr;
                *b = [a[0] - x, a[1] - y];
                *a = [a[0] + x, a[1] + y];
                (wr, wi) = (wr * cos - wi * sin, wr * sin + wi * cos);
            }
        }
    }
}

fn magnitudes(data: &[[f64; 2]]) -> Magnitudes {
    // The mirrored bins cancel cross terms, preserving opposite-polarity notes.
    let power = |[a, b]: [f64; 2]| a * a + b * b;
    let mut magnitude = [0.; N / 2];
    for k in 1..N / 2 {
        magnitude[k] = (power(data[k]) + power(data[N - k])).sqrt();
    }
    magnitude
}

fn pitch_classes(magnitude: &Magnitudes, bin_hz: f64) -> Option<[f64; 12]> {
    let lo = (70. / bin_hz).ceil() as usize;
    let hi = (3500. / bin_hz) as usize;
    let bins = &magnitude[lo..=hi];
    let mean = bins.iter().sum::<f64>() / bins.len() as f64;
    if !mean.is_finite() || mean < 1e-5 {
        return None;
    }
    let geometric = (bins.iter().map(|x| x.max(1e-12).ln()).sum::<f64>() / bins.len() as f64).exp();
    if geometric / mean >= 0.25 {
        return None;
    }
    let mut pitches = [0.; 12];
    for k in lo..=hi {
        let (a, b, c) = (magnitude[k - 1], magnitude[k], magnitude[k + 1]);
        if b <= a || b < c || b < mean * 3. {
            continue;
        }
        let delta = 0.5 * (a - c) / (a - 2. * b + c);
        let note = 69. + 12. * (((k as f64 + delta) * bin_hz) / 440.).log2();
        let error = (note - note.round()).abs();
        if error < 0.4 {
            // Count the main lobe so a pitch between FFT bins retains its weight.
            pitches[note.round() as usize % 12] += (a * a + b * b + c * c) * (1. - error);
        }
    }
    let total = pitches.iter().sum::<f64>();
    (total > 0.).then(|| pitches.map(|v| v / total))
}

fn classify(chroma: [f64; 12]) -> Result<String, Rejection> {
    let max = chroma.iter().copied().fold(0., f64::max);
    if chroma.iter().filter(|&&v| v > 0.14 * max).count() < 3 {
        return Err(Rejection::Insufficient);
    }
    let centered = |values: [f64; 12]| {
        let mean = values.iter().sum::<f64>() / 12.;
        let norm = values
            .iter()
            .map(|x| (x - mean).powi(2))
            .sum::<f64>()
            .sqrt();
        values.map(|v| (v - mean) / norm.max(1e-12))
    };
    let pitches = centered(chroma);
    let mut best = (0., "", "");
    let mut second = 0_f64;
    for (profile, suffix) in [(centered(MAJOR), ""), (centered(MINOR), "m")] {
        for (root, name) in NOTES.iter().enumerate() {
            let score = profile
                .iter()
                .enumerate()
                .map(|(k, v)| v * pitches[(root + k) % 12])
                .sum();
            if score > best.0 {
                second = best.0;
                best = (score, *name, suffix);
            } else {
                second = second.max(score);
            }
        }
    }
    (best.0 >= 0.65 && best.0 - second >= 0.035)
        .then(|| format!("{}{}", best.1, best.2))
        .ok_or(Rejection::Ambiguous {
            score: best.0,
            gap: best.0 - second,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_major_and_sharp_minor_in_antiphase_stereo() {
        for (notes, expected) in [([60., 64., 67.], "C"), ([61., 64., 68.], "C#m")] {
            let samples: Vec<_> = (0..3 * 44100)
                .map(|i| {
                    let t = i as f64 / 44100.;
                    let x = notes
                        .iter()
                        .map(|n| (TAU * t * 440. * 2_f64.powf((n - 69.) / 12.)).sin())
                        .sum::<f64>() as f32
                        * 0.2;
                    [x, -x]
                })
                .collect();
            assert_eq!(estimate(&samples, 44100).ok().as_deref(), Some(expected));
        }
    }

    #[test]
    fn rejects_silence_noise_and_a_single_pitch() {
        let mut samples = vec![[0.; 2]; 24000];
        assert!(estimate(&[], 8000).is_err());
        assert!(estimate(&samples, 8000).is_err());
        let mut seed = 1_u32;
        for frame in &mut samples {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *frame = [seed as i32 as f32 / i32::MAX as f32; 2];
        }
        assert!(estimate(&samples, 8000).is_err());
        for (i, frame) in samples.iter_mut().enumerate() {
            *frame = [(TAU * 440. * i as f64 / 8000.).sin() as f32; 2];
        }
        assert!(estimate(&samples, 8000).is_err());
    }
}
