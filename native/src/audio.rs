use crate::engine::Engine;
pub(crate) mod display;
mod output;
use output::Output;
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
    output_peak: AtomicU32,
    reduction_db: AtomicU32,
    stopping: AtomicBool,
    failed: AtomicBool,
    underruns: AtomicUsize,
    callback_frames: AtomicUsize,
}

pub struct Audio {
    previous: std::cell::Cell<Option<display::Snapshot>>,
    engine: Arc<Mutex<Engine>>,
    status: Arc<Status>,
    worker: Option<JoinHandle<()>>,
    recording: crate::recording::Recorder,
    pub record_input: crate::recording::Input,
    stream: Option<cpal::Stream>,
}

impl Audio {
    pub fn with_cue(audible: bool, cue_output: bool) -> Result<Self, String> {
        let engine = Arc::new(Mutex::new(Engine::default()));
        let status = Arc::new(Status::default());
        let (stream, output) = if audible {
            let (stream, output) = output::open(&status, cue_output)?;
            (Some(stream), Some(output))
        } else {
            (None, None)
        };
        let recording =
            crate::recording::Recorder::new(output.as_ref().map_or(48_000, |out| out.rate));
        let mixer = Arc::clone(&engine);
        let signals = Arc::clone(&status);
        let worker = thread::Builder::new()
            .name("open-play-mix".into())
            .spawn(move || mix(&mixer, &signals, output))
            .map_err(|e| format!("Cannot start mixer: {e}"))?;
        Ok(Self {
            previous: Default::default(),
            engine,
            status,
            worker: Some(worker),
            recording,
            record_input: Default::default(),
            stream,
        })
    }

    #[cfg_attr(any(test, feature = "window-trace"), track_caller)]
    pub fn edit<T>(&self, f: impl FnOnce(&mut Engine) -> T) -> T {
        self.previous.take();
        #[cfg(any(test, feature = "window-trace"))]
        let mut engine = crate::checks::cost::lock(&self.engine);
        #[cfg(not(any(test, feature = "window-trace")))]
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

    // A diagnostic read must not invalidate the next passive paint.
    #[cfg(test)]
    pub(crate) fn inspect<T>(&self, read: impl FnOnce(&Engine) -> T) -> T {
        read(&self.engine.lock().unwrap())
    }

    pub fn record_status(&self) -> crate::recording::Status<'_> {
        self.recording.status()
    }

    pub fn start_recording(&mut self) -> Result<(), String> {
        let path = self.recording.destination()?;
        self.start_recording_at(path)
    }
    #[cfg(test)]
    pub fn set_recording_dir(&mut self, path: std::path::PathBuf) {
        self.recording.set_folder(path);
    }

    pub(crate) fn start_recording_at(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        if self.failed() {
            return Err("Restore the audio output before recording.".into());
        }
        if let Some(mut tap) = self.recording.start(path)? {
            tap.configure(self.record_input);
            self.edit(|e| e.recording = Some(tap));
        }
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        drop(self.edit(|e| e.recording.take()));
        self.recording.stop();
    }
    pub fn poll_recording(&mut self) {
        if self.recording.finished() {
            self.stop_recording();
            self.recording.join();
        }
    }

    // Drain all three block maxima inside the existing snapshot lock so a
    // worker block cannot land between meters and split one overload.
    pub fn take_meter(&self, _locked: &Engine) -> [f32; 3] {
        let s = &self.status;
        [&s.peak, &s.output_peak, &s.reduction_db].map(|v| f32::from_bits(v.swap(0, Relaxed)))
    }

    pub(crate) fn mixer_poisoned(&self) -> bool {
        self.engine.is_poisoned()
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
        // On unwind only detach the recorder. Never run transport logic on a
        // mixer that failed partway through an edit.
        match self.engine.lock() {
            Ok(mut engine) => drop(engine.recording.take()),
            Err(poisoned) => {
                if let Some(tap) = poisoned.into_inner().recording.take() {
                    tap.lost();
                }
            }
        }
        self.recording.stop();
    }
}

fn pause_all(engine: &mut Engine) {
    if let Some(tap) = &engine.recording {
        tap.lost();
    }
    for deck in &mut engine.decks {
        deck.pause();
    }
    engine.transport_changed();
    engine.master_peak = 0.;
    engine.master_output.reset();
    engine.peaks.fill(0.);
}

fn mix(engine: &Mutex<Engine>, status: &Status, mut output: Option<Output>) {
    let mut block = [[0.; 2]; BLOCK];
    let mut headphones = [[0.; 2]; BLOCK];
    let cue_output = output.as_ref().is_some_and(Output::has_cue);
    let rate = output.as_ref().map_or(48_000, |out| out.rate);
    let period = Duration::from_secs_f64(BLOCK as f64 / rate as f64);
    let mut deadline = Instant::now();
    let mut last_write = deadline;
    while !status.stopping.load(Relaxed) && !status.failed.load(Relaxed) {
        if let Some(out) = &output {
            // Follow the device's actual callback size without changing its settings.
            let target = (2 * status.callback_frames.load(Relaxed)).clamp(BLOCK * 3, CAPACITY);
            if CAPACITY - out.slots() + BLOCK > target {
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
            let Ok(mut mixer) = engine.lock() else {
                status.failed.store(true, Relaxed);
                return;
            };
            if cue_output {
                mixer.render_with_cue(&mut block, &mut headphones, rate);
            } else {
                mixer.render(&mut block, rate);
            }
            // Nonnegative finite magnitudes sort in unsigned bit order.
            status.peak.fetch_max(mixer.master_peak.to_bits(), Relaxed);
            status
                .output_peak
                .fetch_max(mixer.master_output.output_peak.to_bits(), Relaxed);
            status
                .reduction_db
                .fetch_max(mixer.master_output.reduction_db.to_bits(), Relaxed);
        }
        if let Some(out) = &mut output {
            if !out.push(&block, &headphones) {
                status.failed.store(true, Relaxed);
                break;
            }
            last_write = Instant::now();
        }
    }
    if status.failed.load(Relaxed)
        && let Ok(mut engine) = engine.lock()
    {
        pause_all(&mut engine);
    }
}

#[cfg(test)]
#[test]
fn interrupted_recording_drains_queued_audio_after_output_failure() {
    use crate::recording::Status as Record;
    let path =
        std::env::temp_dir().join(format!("openplay-output-loss-{}.wav", std::process::id()));
    let mut audio = Audio::with_cue(false, false).unwrap();
    audio.start_recording_at(path.clone()).unwrap();
    let signal = [[0.25, -0.5]; BLOCK + 7];
    audio.edit(|e| {
        e.recording.as_mut().unwrap().capture(&signal, 48000);
        // Simulate CPAL reporting an error while the mixer lock is held.
        audio.status.failed.store(true, Relaxed);
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        audio.poll_recording();
        match audio.record_status() {
            Record::Saved {
                frames,
                warning: Some(reason),
                ..
            } => {
                assert!(reason.contains("disconnected"));
                let wav = crate::media::decode(&path).unwrap();
                assert_eq!(wav.samples.len() as u64, frames);
                assert!(wav.samples.ends_with(&signal));
                break;
            }
            Record::Failed(error) => panic!("{error}"),
            _ => {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
    std::fs::remove_file(path).unwrap();
    assert!(audio.start_recording().is_err());
}

#[cfg(test)]
mod meter_test;

#[cfg(test)]
mod contention;
