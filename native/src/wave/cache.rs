use std::f32::consts::TAU;

const BLOCK: usize = 32;

/// Five bytes per 32 stereo frames, at most 5 MiB under the decoder's frame cap.
/// Values are companded so low-level breaks retain more than linear 8-bit precision.
#[derive(Default, Debug)]
pub struct Detail {
    blocks: Vec<[u8; 5]>,
}

impl Detail {
    pub fn new(samples: &[[f32; 2]], rate: u32) -> Self {
        let [bass, treble] = [200., 2500.].map(|hz| 1. - (-TAU * hz / rate as f32).exp());
        let mut low = [0.; 2];
        let mut upper = [0.; 2];
        let mut blocks = Vec::with_capacity(samples.len().div_ceil(BLOCK));
        for chunk in samples.chunks(BLOCK) {
            let mut peak = 0.0_f32;
            let mut energy = [0.; 4];
            for frame in chunk {
                for ch in 0..2 {
                    let x = frame[ch].clamp(-1., 1.);
                    low[ch] += bass * (x - low[ch]);
                    upper[ch] += treble * (x - upper[ch]);
                    peak = peak.max(x.abs());
                    energy[0] += x * x;
                    energy[1] += low[ch].powi(2);
                    energy[2] += (upper[ch] - low[ch]).powi(2);
                    energy[3] += (x - upper[ch]).powi(2);
                }
            }
            let encode = |x: f32| (255. * x.sqrt()).round() as u8;
            let [rms, lo, mid, hi] = energy.map(|e| encode((e / (2 * chunk.len()) as f32).sqrt()));
            blocks.push([encode(peak), rms, lo, mid, hi]);
        }
        Self { blocks }
    }

    pub(super) fn column(&self, samples: &[[f32; 2]], start: usize, end: usize) -> (f32, [f32; 3]) {
        let mut peak = 0.0_f32;
        let mut energy = 0.;
        let mut bands = [0.; 3];
        let mut cursor = start;
        while cursor < end {
            let index = cursor / BLOCK;
            let next = end.min((index + 1) * BLOCK);
            let Some(&[p, rms, lo, mid, hi]) = self.blocks.get(index) else {
                return (0., [0.; 3]);
            };
            let decode = |x: u8| (x as f32 / 255.).powi(2);

            let block_energy = decode(rms).powi(2);
            // Only the two cut edges need PCM. Measure those exact source frames so
            // a kick on a column boundary cannot move or appear in both columns.
            let weight = if next - cursor == BLOCK {
                peak = peak.max(decode(p));
                energy += block_energy * (2 * BLOCK) as f32;
                (2 * BLOCK) as f32
            } else {
                let mut partial = 0.;
                for frame in &samples[cursor..next] {
                    for sample in frame {
                        let x = sample.clamp(-1., 1.);
                        peak = peak.max(x.abs());
                        partial += x * x;
                    }
                }
                energy += partial;
                partial / block_energy.max(f32::EPSILON)
            };
            bands[0] += decode(lo).powi(2) * weight;
            bands[1] += decode(mid).powi(2) * weight;
            bands[2] += decode(hi).powi(2) * weight;
            cursor = next;
        }
        if peak == 0. {
            return (0., [0.; 3]);
        }
        let rms = (energy / (2 * (end - start)) as f32).sqrt();
        (0.65 * peak + 0.35 * rms.sqrt(), bands.map(f32::sqrt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_peaks_stay_in_one_column_including_partial_tail() {
        for spike in [0, 31, 32, 33, 82, 83, 198] {
            let mut samples = [[0.; 2]; 199];
            samples[spike] = [0., -1.];
            let cache = Detail::new(&samples, 48_000);
            for width in [1, 17, 32, 83, 199] {
                for start in (0..samples.len()).step_by(width) {
                    let end = samples.len().min(start + width);
                    let (height, bands) = cache.column(&samples, start, end);
                    if (start..end).contains(&spike) {
                        let expected = 0.65 + 0.35 / ((2 * (end - start)) as f32).sqrt().sqrt();
                        assert!((height - expected).abs() < 0.002);
                        assert!(bands[2] > bands[0]);
                    } else {
                        assert_eq!((height, bands), (0., [0.; 3]));
                    }
                }
            }
            assert_eq!(cache.column(&samples, 199, 199), (0., [0.; 3]));
        }
    }

    #[test]
    fn opposite_channels_retain_band_dominance_and_quiet_breaks() {
        for (dominant, hz) in [50., 750., 9_000.].into_iter().enumerate() {
            let samples: Vec<_> = (0..8_000)
                .map(|i| {
                    let gain = if i < 4_000 { 0.8 } else { 0.02 };
                    let x = gain * (TAU * hz * i as f32 / 48_000.).sin();
                    [x, -x]
                })
                .collect();
            let cache = Detail::new(&samples, 48_000);
            let (loud, bands) = cache.column(&samples, 501, 3521);
            let (quiet, _) = cache.column(&samples, 4501, 7521);
            assert!(quiet > 0. && quiet < loud * 0.1);
            assert_eq!(bands[dominant], bands.into_iter().fold(0., f32::max));
        }
    }
}
