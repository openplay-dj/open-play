use crate::engine::Engine;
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
    pub fn with_cue(audible: bool, cue_output: bool) -> Result<Self, String> {
        let engine = Arc::new(Mutex::new(Engine::default()));
        let status = Arc::new(Status::default());
        let (stream, output) = if audible {
            let (stream, output) = output::open(&status, cue_output)?;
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
            let mut mixer = engine.lock().unwrap();
            if cue_output {
                mixer.render_with_cue(&mut block, &mut headphones, rate);
            } else {
                mixer.render(&mut block, rate);
            }
            // Nonnegative finite magnitudes sort in unsigned bit order.
            status.peak.fetch_max(mixer.master_peak.to_bits(), Relaxed);
        }
        if let Some(out) = &mut output {
            if !out.push(&block, &headphones) {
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
