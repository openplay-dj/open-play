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

    pub fn import(&mut self, paths: Vec<PathBuf>, preload: bool) {
        for (i, path) in paths.into_iter().enumerate() {
            let row = self.library.add(path);
            if preload && i < self.count {
                self.request(row, i);
            } else if self.library.rows[row].overview.is_empty() && !self.queue.contains(&row) {
                self.queue.push_back(row);
            }
            self.mark_dirty();
        }
        self.save();
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn save(&mut self) {
        if self.dirty {
            if let Err(e) = self.library.save() {
                self.save_error = Some(e);
            } else {
                self.dirty = false;
                self.save_error = None;
            }
        }
    }

    pub fn request(&mut self, row: usize, deck: usize) {
        if deck >= self.count || self.audio.edit(|e| e.decks[deck].playing) {
            self.message = "Pause the deck before loading a different track.".into();
            return;
        }
        self.message.clear();
        self.pending[deck] = Some(row);
        self.queue.retain(|&x| x != row);
        if self.job.as_ref().is_none_or(|j| j.index != row) {
            self.queue.push_front(row);
        }
    }

    pub fn relink(&mut self, row: usize, path: PathBuf) {
        if self.job.is_some() {
            self.message = "Wait for the current import to finish.".into();
            return;
        }
        self.begin(row, path, true);
    }

    fn begin(&mut self, index: usize, path: PathBuf, relink: bool) {
        let (tx, result) = mpsc::sync_channel(1);
        let input = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(media::decode(&input));
        });
        self.job = Some(Job {
            index,
            path,
            relink,
            result,
        });
    }

    pub fn busy(&self) -> bool {
        self.job.is_some() || !self.queue.is_empty()
    }

    pub fn tick(&mut self) {
        if let Some(job) = self.job.take() {
            let result = match job.result.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => {
                    self.job = Some(job);
                    return;
                }
                Err(TryRecvError::Disconnected) => Err("Decoder stopped".into()),
            };
            let i = job.index;
            let is_relink = job.relink;
            if let Err(e) = result.and_then(|t| self.complete(job, Arc::new(t))) {
                if !is_relink {
                    self.failed.insert(i);
                }
                self.message = format!("{} · {e}", title(&self.library.rows[i].path));
                for dest in &mut self.pending {
                    if *dest == Some(i) {
                        *dest = None;
                    }
                }
            }
        }
        if let Some(i) = self.queue.pop_front() {
            self.begin(i, self.library.rows[i].path.clone(), false);
        } else if self.save_error.is_none() {
            self.save();
        }
    }

    fn complete(&mut self, job: Job, track: Arc<Track>) -> Result<(), String> {
        let i = job.index;
        if job.relink {
            self.library.relink(i, job.path.clone())?;
        }
        if self.library.rows[i].path != job.path {
            return Err("Track location changed".into());
        }
        self.library.set_preview(
            i,
            &track.overview,
            track.samples.len() as f64 / track.rate as f64,
        );
        let row = &mut self.library.rows[i];
        row.bpm = track.grid.as_ref().map(|g| g.bpm);
        let grid = row.timing.apply(&track);
        self.failed.remove(&i);
        self.mark_dirty();
        for d in 0..self.count {
            if self.pending[d] != Some(i) {
                continue;
            }
            self.pending[d] = None;
            let retired = self.audio.edit(|engine| {
                let deck = &mut engine.decks[d];
                if deck.playing {
                    return None;
                }
                let old = deck.track.take();
                deck.load(Arc::clone(&track));
                deck.grid = grid.clone();
                engine.transport_changed();
                Some(old)
            });
            // Release the old PCM outside the mixer lock.
            if retired.is_some() {
                self.loaded[d] = Some(job.path.clone());
                if self.editor.is_some_and(|(idx, _)| idx == d) {
                    self.editor = None;
                }
                self.held[d] = false;
            } else {
                self.message = "Deck started playing. Load cancelled.".into();
            }
        }
        Ok(())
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
        self.stop_all();
        self.save();
    }
}
