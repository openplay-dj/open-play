use std::{fs::File, io::ErrorKind, path::Path};

use super::{MAX_FRAMES, TOO_LARGE, identity::Fingerprint, tags};
use symphonia::core::{
    audio::{AudioBufferRef, SampleBuffer, SignalSpec},
    codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3, CodecParameters, DecoderOptions},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    probe::Hint,
};
use symphonia::default::{get_codecs, get_probe};

pub(super) fn with_file<T>(
    path: &Path,
    read: impl FnOnce(File, Hint) -> Result<T, String> + std::panic::UnwindSafe,
) -> Result<T, String> {
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a local audio file.".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(ext);
    }
    // Invalid container fields can trigger assertions inside the codec library.
    std::panic::catch_unwind(|| read(file, hint))
        .map_err(|_| "Invalid or damaged audio file.".to_string())?
}

pub(super) struct Audio {
    pub samples: Vec<[f32; 2]>,
    pub rate: u32,
    pub tags: tags::Tags,
}

pub(super) fn samples(
    file: File,
    hint: Hint,
    mut scan: Option<&mut Fingerprint>,
) -> Result<Audio, String> {
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut probe = get_probe()
        .format(&hint, source, &options, &Default::default())
        .map_err(|e| format!("Cannot read audio file: {e}"))?;
    let mut format = probe.format;
    let tags = if scan.is_some() {
        tags::Tags::default()
    } else {
        tags::read(format.as_mut(), &mut probe.metadata)
    };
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
    if scan.is_none()
        && let Some(frames) = expected
    {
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
            if let Some(scan) = &mut scan
                && let Some(spec) = pcm.spec
            {
                scan.push(spec.rate, &pcm.samples);
                // Keep capacity for the next packet, never the whole recording.
                pcm.samples.clear();
            }
        }
    }
    let rate = pcm.spec.ok_or("No audio samples found.")?.rate;
    if expected.is_some_and(|n| n > pcm.frames as u64)
        || decoder.finalize().verify_ok == Some(false)
    {
        return Err("The audio file is incomplete or damaged.".into());
    }
    Ok(Audio {
        samples: pcm.samples,
        rate,
        tags,
    })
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
    frames: usize,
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
        if frames > MAX_FRAMES - self.frames {
            return Err(TOO_LARGE.into());
        }
        self.frames += frames;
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
