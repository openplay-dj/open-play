use crate::grid::{BpmRange, Phase};
use std::{f32::consts::TAU, path::Path};

mod identity;
mod reader;
pub use identity::{identity, sample_digest};
pub mod artwork;
pub mod tags;
pub struct Track {
    pub tags: tags::Tags,
    pub key: Option<String>,
    pub grid: Option<std::sync::Arc<crate::grid::Grid>>,
    pub detail: crate::wave::Detail,
    pub samples: Vec<[f32; 2]>,
    pub rate: u32,
    /// Low, mid, high. Each value is the square root of stereo RMS, capped at 1.
    pub overview: Vec<[f32; 3]>,
}

const BINS: usize = 1600;
const MAX_FRAMES: usize =
    (256 * 1024 * 1024 - BINS * size_of::<[f32; 3]>()) / size_of::<[f32; 2]>();
const TOO_LARGE: &str = "This track exceeds the 256 MiB decoded audio limit.";

#[cfg(test)]
pub fn decode(path: &Path) -> Result<Track, String> {
    decode_with(path, Phase::BassAttack)
}

pub fn decode_with(path: &Path, phase: Phase) -> Result<Track, String> {
    decode_selected(path, phase, Some(BpmRange::default()), true).map(|(track, _)| track)
}

/// Skipped fields stay empty. Custom tempo ranges use the current BassAttack
/// detector, while the import range respects the track's saved phase version.
pub fn decode_selected(
    path: &Path,
    phase: Phase,
    tempo: Option<BpmRange>,
    key: bool,
) -> Result<(Track, Option<crate::key::Rejection>), String> {
    decode_window(path, phase, tempo, key, None)
}

/// Limit only the evidence for tempo and key. Playback, both waveform
/// resolutions, source identity and loudness always use the complete file.
pub fn decode_window(
    path: &Path,
    phase: Phase,
    tempo: Option<BpmRange>,
    key: bool,
    window_seconds: Option<u16>,
) -> Result<(Track, Option<crate::key::Rejection>), String> {
    reader::with_file(path, |file, hint| {
        let reader::Audio {
            samples,
            rate,
            tags,
        } = reader::samples(file, hint, None)?;
        let overview = overview(&samples, rate);
        let end = window_seconds.map_or(samples.len(), |seconds| {
            usize::from(seconds)
                .saturating_mul(rate as usize)
                .min(samples.len())
        });
        let evidence = &samples[..end];
        let grid = tempo.and_then(|range| {
            if range == BpmRange::default() {
                crate::grid::analyze_with(evidence, rate, phase)
            } else {
                range.analyze(evidence, rate)
            }
        });
        let (key, reason) = if key {
            match crate::key::estimate(evidence, rate) {
                Ok(k) => (Some(k), None),
                Err(issue) => (None, Some(issue)),
            }
        } else {
            (None, None)
        };
        Ok((
            Track {
                tags,
                key,
                grid: grid.map(std::sync::Arc::new),
                detail: crate::wave::Detail::new(&samples, rate),
                samples,
                rate,
                overview,
            },
            reason,
        ))
    })
}

fn overview(samples: &[[f32; 2]], rate: u32) -> Vec<[f32; 3]> {
    let bins = samples.len().min(BINS);
    let mut result = Vec::with_capacity(bins);
    let coefficient = |hz: f32| 1.0 - (-TAU * hz / rate as f32).exp();
    let (bass, treble) = (coefficient(200.0), coefficient(2500.0));
    let mut low = [0.0; 2];
    let mut low_mid = [0.0; 2];
    for bin in 0..bins {
        let slice = &samples[bin * samples.len() / bins..(bin + 1) * samples.len() / bins];
        let mut energy = [0.0; 3];
        for frame in slice {
            for ch in 0..2 {
                let x = frame[ch].clamp(-1.0, 1.0);
                low[ch] += bass * (x - low[ch]);
                low_mid[ch] += treble * (x - low_mid[ch]);
                let mid = low_mid[ch] - low[ch];
                let high = x - low_mid[ch];
                energy[0] += low[ch] * low[ch];
                energy[1] += mid * mid;
                energy[2] += high * high;
            }
        }
        result.push(energy.map(|e| (e / (slice.len() * 2) as f32).sqrt().sqrt().min(1.0)));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};

    #[test]
    fn selected_decode_keeps_audio_and_previews_when_tempo_is_skipped() {
        let path =
            std::env::temp_dir().join(format!("open-play-{}-fields.wav", std::process::id()));
        File::create_new(&path)
            .unwrap()
            .write_all(&crate::checks::recovery::fixture_wav())
            .unwrap();
        let tempo = decode_selected(&path, Phase::Legacy, Some(BpmRange::default()), false);
        let key = decode_selected(&path, Phase::Legacy, None, true);
        std::fs::remove_file(path).unwrap();
        let ((tempo, skipped), (key, _)) = (tempo.unwrap(), key.unwrap());
        assert!(skipped.is_none());
        assert!(tempo.key.is_none() && key.grid.is_none());
        let expected = crate::grid::analyze_with(&key.samples, key.rate, Phase::Legacy).unwrap();
        assert_eq!(tempo.grid.unwrap().beat_at(0.), expected.beat_at(0.));
        assert_eq!(tempo.samples, key.samples);
        assert_eq!(tempo.overview, key.overview);
    }

    #[test]
    fn mono_wav_preserves_rate_and_silence_and_rejects_a_missing_tail() {
        let path = std::env::temp_dir().join(format!("open-play-{}-mono.wav", std::process::id()));
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + 6400u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(32000u32.to_le_bytes());
        wav.extend(64000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(6400u32.to_le_bytes());
        wav.extend([0; 3200]);
        for _ in 0..1600 {
            wav.extend(16384i16.to_le_bytes());
        }
        let mut fixture = File::create_new(&path).unwrap();
        fixture.write_all(&wav).unwrap();
        let full = decode(&path);
        let fingerprint = identity(&path);
        fixture.set_len(wav.len() as u64 - 2).unwrap();
        let shortened = decode(&path);
        let partial = identity(&path);
        drop(fixture);
        std::fs::remove_file(path).unwrap();
        let track = full.unwrap();
        assert_eq!(track.rate, 32000);
        assert_eq!(track.samples.len(), 3200);
        assert_eq!(track.samples[3199], [0.5; 2]);
        assert_eq!(track.overview.len(), BINS);
        assert_eq!(track.overview[799], [0.0; 3]);
        assert!(track.overview[1599][0] > 0.6);
        assert!(shortened.is_err() && partial.is_err());
        assert_eq!(
            fingerprint.unwrap(),
            sample_digest(track.rate, &track.samples)
        );
    }
}
