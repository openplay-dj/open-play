mod loading;
mod performance;
pub mod session;
pub mod timing;
use crate::{
    audio::Audio,
    engine::Deck,
    library::Library,
    media::{self, Track},
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
};

struct Job {
    index: usize,
    path: PathBuf,
    relink: bool,
    result: Receiver<Result<Track, String>>,
}

pub struct Studio {
    session_load: session::SessionLoad,
    pub audio: Audio,
    pub audible: bool,
    pub count: usize,
    pub library: Library,
    pub loaded: [Option<PathBuf>; 4],
    pub pending: [Option<usize>; 4],
    pub held: [bool; 4],
    pub search: String,
    pub message: String,
    pub failed: std::collections::HashSet<usize>,
    pub zoom: f64,
    pub pads: Option<usize>,
    pub generation: u64,
    pub editor: Option<(usize, f64)>,
    pub save_error: Option<String>,
    queue: VecDeque<usize>,
    job: Option<Job>,
    dirty: bool,
}

pub fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Studio {
    pub fn new(count: usize, file: Option<PathBuf>, audible: bool) -> Result<Self, String> {
        let library = Library::open(file)?;
        Ok(Self {
            session_load: Default::default(),
            audio: Audio::new(audible)?,
            audible,
            count,
            library,
            loaded: Default::default(),
            pending: [None; 4],
            held: [false; 4],
            search: String::new(),
            message: String::new(),
            failed: Default::default(),
            zoom: 4.,
            pads: None,
            generation: 0,
            editor: None,
            save_error: None,
            queue: VecDeque::new(),
            job: None,
            dirty: false,
        })
    }

    pub fn set_count(&mut self, n: usize) {
        if n == 2 && self.audio.edit(|e| e.decks[2..].iter().any(|d| d.playing)) {
            self.message = "Pause C and D before switching to two decks.".into();
            return;
        }
        if n == 2 {
            self.pending[2..].fill(None);
            self.pads = None;
            if self.editor.is_some_and(|(d, _)| d >= 2) {
                self.editor = None;
            }
            self.audio.edit(|e| {
                e.unsync(2);
                e.unsync(3);
                e.transport_changed();
            });
        }
        self.count = n;
        self.message.clear();
    }

    pub fn act(&mut self, d: usize, action: fn(&mut Deck)) {
        self.pending[d] = None;
        self.audio.edit(|e| {
            action(&mut e.decks[d]);
            e.transport_changed();
        });
    }

    pub fn stop_all(&mut self) {
        self.pending.fill(None);
        self.held.fill(false);
        self.audio.edit(|e| {
            e.decks.iter_mut().for_each(Deck::pause);
            e.transport_changed();
        });
    }

    pub fn release_cues(&mut self) {
        for d in 0..4 {
            if std::mem::take(&mut self.held[d]) {
                self.act(d, Deck::cue_up);
            }
        }
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        self.capture_session();
        self.stop_all();
        self.save();
    }
}
