// The mix thread publishes frames only. The writer owns the file until
// finalization, including on device loss, queue exhaustion and app shutdown.
mod input;
pub use input::{Input, Source};
mod wav;
pub(crate) use wav::recovery::recover;
mod writer;
use rtrb::{Producer, RingBuffer};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU8, AtomicU64,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

const LIVE: u8 = 0;
const STOP: u8 = 1;
const OVERFLOW: u8 = 2;
const LOST: u8 = 3;
const RATE_CHANGE: u8 = 4;
type Frame = [f32; 2];

#[derive(Debug, Clone, Copy)]
pub enum Status<'a> {
    Idle,
    Recording {
        seconds: u64,
        path: &'a Path,
    },
    Finishing,
    Saved {
        parts: u32,
        path: &'a Path,
        frames: u64,
        warning: Option<&'a str>,
    },
    Failed(&'a str),
}

#[derive(Default)]
struct Progress {
    frames: AtomicU64,
    end: AtomicU8,
    clipped: AtomicBool,
}

pub struct Tap {
    input: Input,
    gain: f32,
    target: f32,
    remaining: u32,
    peak: f32,
    out: Producer<Frame>,
    state: Arc<Progress>,
    rate: u32,
}
impl Tap {
    fn publish(&mut self, frames: &[Frame], rate: u32) {
        if self.state.end.load(Acquire) != LIVE {
            return;
        }
        if rate != self.rate {
            self.state.end.store(RATE_CHANGE, Release);
        } else if self.out.push_entire_slice(frames).is_err() {
            self.state.end.store(OVERFLOW, Release);
        } else {
            // The live meter resets when read. Retain overloads for the saved take.
            if self.peak > 1. {
                self.state.clipped.store(true, Relaxed);
            }
            self.state.frames.fetch_add(frames.len() as u64, Relaxed);
        }
    }
    pub fn lost(&self) {
        let _ = self
            .state
            .end
            .compare_exchange(LIVE, LOST, Release, Relaxed);
    }
}

struct Session {
    worker: JoinHandle<Result<Saved, String>>,
    state: Arc<Progress>,
    path: PathBuf,
}
struct Saved {
    parts: u32,
    frames: u64,
    warning: Option<String>,
    path: PathBuf,
}
pub struct Recorder {
    rate: u32,
    folder: Option<PathBuf>,
    session: Option<Session>,
    result: Option<Result<Saved, String>>,
}

impl Recorder {
    pub(crate) fn busy(&self) -> bool {
        self.session.is_some()
    }

    pub(crate) fn inherit_idle(&mut self, old: &mut Self) {
        debug_assert!(!self.busy() && !old.busy());
        self.folder = old.folder.take();
        self.result = old.result.take();
    }

    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            folder: std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join("Music/Open Play/Recordings")),
            session: None,
            result: None,
        }
    }
    #[cfg(test)]
    pub fn set_folder(&mut self, path: PathBuf) {
        self.folder = Some(path);
    }
    pub(crate) fn folder(&self) -> Result<&Path, String> {
        self.folder
            .as_deref()
            .ok_or_else(|| "No home folder available for recording.".into())
    }
    pub fn destination(&self) -> Result<PathBuf, String> {
        let folder = self.folder()?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "Check the system clock.")?
            .as_millis();
        Ok(folder.join(format!("Open Play {stamp}.wav")))
    }
    pub fn status(&self) -> Status<'_> {
        if let Some(s) = &self.session {
            if s.state.end.load(Acquire) != LIVE || s.worker.is_finished() {
                return Status::Finishing;
            }
            return Status::Recording {
                seconds: s.state.frames.load(Relaxed) / u64::from(self.rate),
                path: &s.path,
            };
        }
        match &self.result {
            None => Status::Idle,
            Some(Ok(s)) => Status::Saved {
                parts: s.parts,
                path: &s.path,
                frames: s.frames,
                warning: s.warning.as_deref(),
            },
            Some(Err(e)) => Status::Failed(e),
        }
    }
    pub fn start(&mut self, path: PathBuf) -> Result<Option<Tap>, String> {
        match self.status() {
            Status::Recording { .. } => return Ok(None),
            Status::Finishing => return Err("Wait for the current recording to finish.".into()),
            _ => {}
        }
        let rate = self.rate;
        let (out, input) = RingBuffer::new((rate as usize).clamp(48000, 192000) * 2);
        let state = Arc::new(Progress::default());
        let target = path.clone();
        let progress = Arc::clone(&state);
        let worker = thread::Builder::new()
            .name("open-play-record".into())
            .spawn(move || writer::run(input, progress, target, rate))
            .map_err(|e| format!("Cannot start recording: {e}"))?;
        self.session = Some(Session {
            worker,
            state: state.clone(),
            path,
        });
        self.result = None;
        Ok(Some(Tap {
            state,
            out,
            rate,
            input: Input::default(),
            gain: 1.,
            target: 1.,
            remaining: 0,
            peak: 0.,
        }))
    }
    // Called after the UI has removed the producer under the engine lock.
    pub fn stop(&self) {
        if let Some(s) = &self.session {
            let _ = s.state.end.compare_exchange(LIVE, STOP, Release, Relaxed);
            s.worker.thread().unpark();
        }
    }
    pub fn finished(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.worker.is_finished())
    }
    pub fn join(&mut self) {
        if let Some(s) = self.session.take() {
            self.result = Some(s.worker.join().unwrap_or_else(|_| {
                Err(format!(
                    "Recording writer stopped unexpectedly. Check {}",
                    s.path.display()
                ))
            }));
        }
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
        self.join();
    }
}
