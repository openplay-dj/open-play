use std::{f32::consts::TAU, fs::File, io::ErrorKind, path::Path};

use crate::grid::{BpmRange, Phase};
use symphonia::core::{
    audio::{AudioBufferRef, SampleBuffer, SignalSpec},
    codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3, CodecParameters, DecoderOptions},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    probe::Hint,
};
use symphonia::default::{get_codecs, get_probe};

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
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a local audio file.".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(ext);
    }
    // Invalid container fields can trigger assertions inside the codec library.
    std::panic::catch_unwind(|| read_track(file, hint, phase, tempo, key))
        .map_err(|_| "Invalid or damaged audio file.".to_string())?
}

fn read_track(
    file: File,
    hint: Hint,
    phase: Phase,
    tempo: Option<BpmRange>,
    key: bool,
) -> Result<(Track, Option<crate::key::Rejection>), String> {
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut probe = get_probe()
        .format(&hint, source, &options, &Default::default())
        .map_err(|e| format!("Cannot read audio file: {e}"))?;
    let mut format = probe.format;
    let tags = tags::read(format.as_mut(), &mut probe.metadata);
    let track = format
        .tracks()
        .iter()
        .find(|t| get_codecs().get_codec(t.codec_params.codec).is_some())
        .ok_or("No supported audio stream found.")?;
    let id = track.id;
    let params = &track.codec_params;
    let expected = declared_frames(params);
    if expected.is_some_and(|n| n > MAX_FRAMES as u64) {
        return Err(TOO_LARGE.into());
    }
    let mut decoder = get_codecs()
        .make(params, &DecoderOptions { verify: true })
        .map_err(|e| format!("Cannot open audio stream: {e}"))?;
    let mut pcm = Pcm::default();
    if let Some(frames) = expected {
        pcm.samples
            .try_reserve_exact(frames as usize)
            .map_err(|_| "Not enough memory to load this track.")?;
    }
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Cannot read audio packet: {e}")),
        };
        if packet.track_id() == id {
            let audio = decoder
                .decode(&packet)
                .map_err(|e| format!("Cannot decode audio: {e}"))?;
            pcm.append(audio)?;
        }
    }
    let rate = pcm.spec.ok_or("No audio samples found.")?.rate;
    if expected.is_some_and(|n| n > pcm.samples.len() as u64)
        || decoder.finalize().verify_ok == Some(false)
    {
        return Err("The audio file is incomplete or damaged.".into());
    }
    let overview = overview(&pcm.samples, rate);
    let grid = tempo.and_then(|range| {
        if range == BpmRange::default() {
            crate::grid::analyze_with(&pcm.samples, rate, phase)
        } else {
            range.analyze(&pcm.samples, rate)
        }
    });
    let (key, reason) = if key {
        match crate::key::estimate(&pcm.samples, rate) {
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
            detail: crate::wave::Detail::new(&pcm.samples, rate),
            samples: pcm.samples,
            rate,
            overview,
        },
        reason,
    ))
}

fn declared_frames(params: &CodecParameters) -> Option<u64> {
    // Untagged MP3 and raw ADTS streams can report bitrate estimates. Container
    // timestamps can also have a different time base from the PCM samples.
    if (params.codec == CODEC_TYPE_MP3 && params.delay.is_none())
        || (params.codec == CODEC_TYPE_AAC && params.extra_data.is_none())
        || params
            .time_base
            .is_some_and(|tb| tb.numer != 1 || Some(tb.denom) != params.sample_rate)
    {
        return None;
    }
    params.n_frames
}

#[derive(Default)]
struct Pcm {
    samples: Vec<[f32; 2]>,
    spec: Option<SignalSpec>,
    scratch: Option<SampleBuffer<f32>>,
}

impl Pcm {
    fn append(&mut self, audio: AudioBufferRef<'_>) -> Result<(), String> {
        let frames = audio.frames();
        if frames == 0 {
            return Ok(());
        }
        let spec = *audio.spec();
        let channels = spec.channels.count();
        if !(1..=2).contains(&channels) {
            return Err("Choose a mono or stereo file.".into());
        }
        if spec.rate == 0 || *self.spec.get_or_insert(spec) != spec {
            return Err("Invalid or changing audio format.".into());
        }
        if frames > MAX_FRAMES - self.samples.len() {
            return Err(TOO_LARGE.into());
        }
        let needed = self.samples.len() + frames;
        if needed > self.samples.capacity() {
            let target = needed.max(self.samples.capacity() * 2).min(MAX_FRAMES);
            self.samples
                .try_reserve_exact(target - self.samples.len())
                .map_err(|_| "Not enough memory to load this track.")?;
        }
        let buf = self
            .scratch
            .get_or_insert_with(|| SampleBuffer::new(frames as u64, spec));
        if buf.capacity() < frames * channels {
            *buf = SampleBuffer::new(frames as u64, spec);
        }
        buf.copy_interleaved_ref(audio);
        for frame in buf.samples().chunks_exact(channels) {
            let [left, right] = [frame[0], frame[channels - 1]];
            if !left.is_finite() || !right.is_finite() {
                return Err("Invalid audio samples.".into());
            }
            self.samples.push([left, right]);
        }
        Ok(())
    }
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
    use std::io::Write;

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
        fixture.set_len(wav.len() as u64 - 2).unwrap();
        let shortened = decode(&path);
        drop(fixture);
        std::fs::remove_file(path).unwrap();
        let track = full.unwrap();
        assert_eq!(track.rate, 32000);
        assert_eq!(track.samples.len(), 3200);
        assert_eq!(track.samples[3199], [0.5; 2]);
        assert_eq!(track.overview.len(), BINS);
        assert_eq!(track.overview[799], [0.0; 3]);
        assert!(track.overview[1599][0] > 0.6);
        assert!(shortened.is_err());
    }
}
