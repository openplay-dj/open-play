use crate::engine::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Frame = [f32; 2];
const BLOCK: usize = 256;
const CAPACITY: usize = 16_384;

#[derive(Default)]
struct Status {
    peak: AtomicU32,
    stopping: AtomicBool,
    failed: AtomicBool,
    underruns: AtomicUsize,
    callback_frames: AtomicUsize,
}

pub struct Audio {
    engine: Arc<Mutex<Engine>>,
    status: Arc<Status>,
    worker: Option<JoinHandle<()>>,
    stream: Option<cpal::Stream>,
}

impl Audio {
    pub fn new(audible: bool) -> Result<Self, String> {
        let engine = Arc::new(Mutex::new(Engine::default()));
        let status = Arc::new(Status::default());
        let (stream, output) = if audible {
            let (stream, output) = open_output(&status)?;
            (Some(stream), Some(output))
        } else {
            (None, None)
        };
        let mixer = Arc::clone(&engine);
        let signals = Arc::clone(&status);
        let worker = thread::Builder::new()
            .name("open-play-mix".into())
            .spawn(move || mix(&mixer, &signals, output))
            .map_err(|e| format!("Cannot start mixer: {e}"))?;
        Ok(Self {
            engine,
            status,
            worker: Some(worker),
            stream,
        })
    }

    pub fn edit<T>(&self, f: impl FnOnce(&mut Engine) -> T) -> T {
        #[cfg(test)]
        let mut engine =
            crate::checks::cost::measure(|c| &mut c.lock_wait, || self.engine.lock().unwrap());
        #[cfg(not(test))]
        let mut engine = self.engine.lock().unwrap();
        if self.failed() {
            pause_all(&mut engine);
        }
        let result = f(&mut engine);
        if self.failed() {
            pause_all(&mut engine);
        }
        result
    }

    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.status.peak.swap(0, Relaxed))
    }

    pub fn failed(&self) -> bool {
        self.status.failed.load(Relaxed)
    }

    pub fn underruns(&self) -> usize {
        self.status.underruns.load(Relaxed)
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.status.stopping.store(true, Relaxed);
        drop(self.stream.take());
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn pause_all(engine: &mut Engine) {
    for deck in &mut engine.decks {
        deck.pause();
    }
    engine.transport_changed();
    engine.master_peak = 0.;
    engine.peaks.fill(0.);
}

struct Output {
    queue: Producer<Frame>,
    rate: u32,
}

fn open_output(status: &Arc<Status>) -> Result<(cpal::Stream, Output), String> {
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
    let config = if default.channels() == 2 && default.sample_format() == cpal::SampleFormat::F32 {
        default.config()
    } else {
        device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .filter(|c| c.channels() == 2 && c.sample_format() == cpal::SampleFormat::F32)
            .find_map(|c| c.try_with_sample_rate(rate))
            .ok_or("The output device needs stereo f32 support at its current sample rate.")?
            .config()
    };
    let (mut queue, mut input) = RingBuffer::new(CAPACITY);
    // Core Audio may begin rendering as soon as the stream is constructed.
    queue.push_entire_slice(&[[0.; 2]; BLOCK * 4]).unwrap();
    let data_status = Arc::clone(status);
    let errors = Arc::clone(status);
    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _| fill(data, &mut input, &data_status),
            move |_| errors.failed.store(true, Relaxed),
            None,
        )
        .map_err(|e| format!("Cannot open audio output: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Cannot start audio output: {e}"))?;
    Ok((
        stream,
        Output {
            queue,
            rate: rate.0,
        },
    ))
}

fn fill(data: &mut [f32], input: &mut Consumer<Frame>, status: &Status) {
    if status.failed.load(Relaxed) || status.stopping.load(Relaxed) {
        data.fill(0.);
        return;
    }
    let (frames, tail) = data.as_chunks_mut::<2>();
    tail.fill(0.);
    status.callback_frames.store(frames.len(), Relaxed);
    let (_, missing) = input.pop_partial_slice(frames);
    if !missing.is_empty() {
        missing.fill([0.; 2]);
        status.underruns.fetch_add(1, Relaxed);
    }
}

fn mix(engine: &Mutex<Engine>, status: &Status, mut output: Option<Output>) {
    let mut block = [[0.; 2]; BLOCK];
    let rate = output.as_ref().map_or(48_000, |out| out.rate);
    let period = Duration::from_secs_f64(BLOCK as f64 / rate as f64);
    let mut deadline = Instant::now();
    let mut last_write = deadline;
    while !status.stopping.load(Relaxed) && !status.failed.load(Relaxed) {
        if let Some(out) = &output {
            // Follow the device's actual callback size without changing its settings.
            let target = (2 * status.callback_frames.load(Relaxed)).clamp(BLOCK * 3, CAPACITY);
            if CAPACITY - out.queue.slots() + BLOCK > target {
                // Some default-device backends can stop calling us without an error.
                if last_write.elapsed() > Duration::from_secs(2) {
                    status.failed.store(true, Relaxed);
                    break;
                }
                thread::park_timeout(Duration::from_millis(1));
                continue;
            }
        } else {
            let now = Instant::now();
            if now < deadline {
                thread::park_timeout(deadline - now);
                continue;
            }
            if now - deadline > Duration::from_millis(100) {
                deadline = now;
            }
            deadline += period;
        }
        {
            let mut mixer = engine.lock().unwrap();
            mixer.render(&mut block, rate);
            // Nonnegative finite magnitudes sort in unsigned bit order.
            status.peak.fetch_max(mixer.master_peak.to_bits(), Relaxed);
        }
        if let Some(out) = &mut output {
            if out.queue.push_entire_slice(&block).is_err() {
                status.failed.store(true, Relaxed);
                break;
            }
            last_write = Instant::now();
        }
    }
    if status.failed.load(Relaxed) {
        pause_all(&mut engine.lock().unwrap());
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
}
