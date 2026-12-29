use super::{BLOCK, CAPACITY, Frame, Status};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{Arc, atomic::Ordering::Relaxed};

enum Queue {
    Stereo(Producer<Frame>),
    Monitor(Producer<[f32; 4]>),
}

pub(super) struct Output {
    queue: Queue,
    pub(super) rate: u32,
}

impl Output {
    pub(super) fn has_cue(&self) -> bool {
        matches!(self.queue, Queue::Monitor(_))
    }

    pub(super) fn slots(&self) -> usize {
        match &self.queue {
            Queue::Stereo(queue) => queue.slots(),
            Queue::Monitor(queue) => queue.slots(),
        }
    }

    // Both pairs travel in a single frame so an underrun silences both together.
    pub(super) fn push(&mut self, master: &[Frame; BLOCK], headphones: &[Frame; BLOCK]) -> bool {
        match &mut self.queue {
            Queue::Stereo(queue) => queue.push_entire_slice(master).is_ok(),
            Queue::Monitor(queue) => {
                let frames: [[f32; 4]; BLOCK] = std::array::from_fn(|i| {
                    let [l, r] = master[i];
                    let [cue_l, cue_r] = headphones[i];
                    [l, r, cue_l, cue_r]
                });
                queue.push_entire_slice(&frames).is_ok()
            }
        }
    }
}

pub(super) fn open(
    status: &Arc<Status>,
    cue_output: bool,
) -> Result<(cpal::Stream, Output), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("No audio output device found.")?;
    // CPAL 0.16 only installs its Core Audio disconnect listener on explicit devices.
    // Pin the current output so unplugging it cannot redirect playback to speakers.
    #[cfg(target_os = "macos")]
    let device = {
        let name = device.name().map_err(|e| e.to_string())?;
        let mut matches = host
            .output_devices()
            .map_err(|e| e.to_string())?
            .filter(|candidate| candidate.name().is_ok_and(|n| n == name));
        let selected = matches
            .next()
            .ok_or("The selected audio output is unavailable.")?;
        if matches.next().is_some() {
            return Err(
                "Multiple audio outputs have the same name. Select a unique output.".into(),
            );
        }
        selected
    };
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = default.sample_rate();
    if rate.0 == 0 {
        return Err("The audio device reported a zero sample rate.".into());
    }
    let channels = if cue_output { 4 } else { 2 };
    let config = if default.channels() == channels
        && default.sample_format() == cpal::SampleFormat::F32
    {
        default.config()
    } else {
        device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .filter(|c| c.channels() == channels && c.sample_format() == cpal::SampleFormat::F32)
            .find_map(|c| c.try_with_sample_rate(rate))
            .ok_or(if cue_output {
                "Cue output requires a four-channel f32 device at its current sample rate."
            } else {
                "The output device needs stereo f32 support at its current sample rate."
            })?
            .config()
    };
    let (stream, queue) = if cue_output {
        let (stream, queue) = stream::<4>(&device, &config, status)?;
        (stream, Queue::Monitor(queue))
    } else {
        let (stream, queue) = stream::<2>(&device, &config, status)?;
        (stream, Queue::Stereo(queue))
    };
    Ok((
        stream,
        Output {
            queue,
            rate: rate.0,
        },
    ))
}

fn stream<const N: usize>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    status: &Arc<Status>,
) -> Result<(cpal::Stream, Producer<[f32; N]>), String> {
    let (mut queue, mut input) = RingBuffer::new(CAPACITY);
    // Core Audio may begin rendering as soon as the stream is constructed.
    queue
        .push_entire_slice(&[[0.; N]; BLOCK * 4])
        .map_err(|_| "Cannot prime output queue.")?;
    let data_status = Arc::clone(status);
    let errors = Arc::clone(status);
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], _| fill(data, &mut input, &data_status),
            move |_| errors.failed.store(true, Relaxed),
            None,
        )
        .map_err(|e| format!("Cannot open audio output: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Cannot start audio output: {e}"))?;
    Ok((stream, queue))
}

fn fill<const N: usize>(data: &mut [f32], input: &mut Consumer<[f32; N]>, status: &Status) {
    if status.failed.load(Relaxed) || status.stopping.load(Relaxed) {
        data.fill(0.);
        return;
    }
    let (frames, tail) = data.as_chunks_mut::<N>();
    tail.fill(0.);
    status.callback_frames.store(frames.len(), Relaxed);
    let (_, missing) = input.pop_partial_slice(frames);
    if !missing.is_empty() {
        missing.fill([0.; N]);
        status.underruns.fetch_add(1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_silences_only_missing_frames_and_counts_once() {
        let status = Status::default();
        let (mut queue, mut input) = RingBuffer::new(4);
        queue.push([0.1, -0.2]).unwrap();
        let mut data = [1.; 6];
        fill(&mut data, &mut input, &status);
        assert_eq!(data, [0.1, -0.2, 0., 0., 0., 0.]);
        assert_eq!(status.underruns.load(Relaxed), 1);

        queue.push([1.; 2]).unwrap();
        status.failed.store(true, Relaxed);
        fill(&mut data, &mut input, &status);
        assert_eq!(data, [0.; 6]);
        assert_eq!(status.underruns.load(Relaxed), 1);
    }

    #[test]
    fn monitor_output_preserves_both_pairs_at_callback_boundaries() {
        let status = Status::default();
        let (queue, mut input) = RingBuffer::new(BLOCK);
        let mut output = Output {
            queue: Queue::Monitor(queue),
            rate: 48000,
        };
        let master = std::array::from_fn(|i| [i as f32 / 512., -0.25]);
        let cue = std::array::from_fn(|i| [-0.5, 1. - i as f32 / 512.]);
        assert!(output.push(&master, &cue));
        let mut data = [f32::NAN; 4 * BLOCK + 5];
        fill(&mut data[..12], &mut input, &status);
        assert_eq!(status.callback_frames.load(Relaxed), 3);
        fill(&mut data[12..], &mut input, &status);
        for (i, frame) in data[..BLOCK * 4].chunks_exact(4).enumerate() {
            assert_eq!(frame[..2], master[i]);
            assert_eq!(frame[2..], cue[i]);
        }
        assert_eq!(data[BLOCK * 4..], [0.; 5]);
        assert_eq!(status.underruns.load(Relaxed), 1);
        assert!(output.push(&master, &cue));
        status.failed.store(true, Relaxed);
        fill(&mut data, &mut input, &status);
        assert!(data.iter().all(|v| *v == 0.));
        assert_eq!(status.underruns.load(Relaxed), 1);
    }
}
