use super::*;
impl Studio {
    pub fn import(&mut self, paths: Vec<PathBuf>, preload: bool) {
        let mut paths = paths.into_iter();
        if preload {
            for (deck, path) in paths.by_ref().take(self.count).enumerate() {
                let row = self.register(path);
                self.request(row, deck);
            }
        }
        if paths.len() > 0 {
            self.imports.push_back(folders::Batch::files(paths));
            self.register_batch();
        }
        if self.imports.is_empty() && self.save_error.is_none() {
            self.save();
        }
    }

    fn register(&mut self, path: PathBuf) -> usize {
        let count = self.library.rows.len();
        let row = self.library.add(path);
        if row == count {
            self.mark_batch();
        }
        if self.library.rows[row].overview.is_empty()
            && self.job.as_ref().is_none_or(|j| j.index != row)
        {
            self.queue.insert(row);
        }
        row
    }

    // Budget registration separately from decoding. A large drop must not
    // monopolize the same thread that reads the faders and draws the lanes.
    fn register_batch(&mut self) {
        let Some(mut batch) = self.imports.pop_front() else {
            return;
        };
        let start = std::time::Instant::now();
        for _ in 0..128 {
            let Some(path) = batch.paths.next() else {
                break;
            };
            let row = self.register(path);
            batch.accepted(row);
            if start.elapsed() >= std::time::Duration::from_millis(2) {
                break;
            }
        }
        if batch.paths.len() > 0 {
            self.imports.push_front(batch);
        } else if let Some(status) = batch.finish(&mut self.library) {
            self.message = status;
            self.mark_dirty();
        }
    }

    pub fn request(&mut self, row: usize, deck: usize) {
        if deck >= self.count || self.audio.edit(|e| e.decks[deck].playing) {
            self.message = "Pause the deck before loading a different track.".into();
            return;
        }
        self.message.clear();
        self.cancel_restore(deck);
        self.advance_deck(deck);
        self.pending[deck] = Some(row);
    }

    pub(super) fn advance_deck(&mut self, d: usize) {
        self.scratch.forget(d);
        self.audio.edit(|e| {
            e.decks[d].end_scratch();
            e.decks[d].end_roll();
            e.decks[d].bend = 0.;
        });
        self.taps[d] = Default::default();
        self.pitch[d].reset_display();
        self.pitch_cue[d] = 0;
        self.pitch_play.reset(d);
        self.deck_epoch[d] = self.deck_epoch[d].wrapping_add(1);
        if self.editor.is_some_and(|(idx, _)| idx == d) {
            self.editor = None;
        }
        if self.pads == Some(d) {
            self.pads = None;
        }
        self.held[d] = false;
    }

    pub fn registering(&self) -> bool {
        !self.imports.is_empty()
    }

    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    fn next_row(&mut self) -> Option<usize> {
        // Four explicit deck requests always take priority over background analysis.
        if let Some(&row) = self.pending.iter().flatten().next() {
            self.queue.remove(&row);
            return Some(row);
        }
        if self.preparation_paused {
            return None;
        }
        self.queue.pop_first()
    }

    pub fn relink(&mut self, row: usize, path: PathBuf) {
        if self.job.is_some() {
            self.message = "Wait for the current import to finish.".into();
            return;
        }
        if row >= self.library.rows.len() {
            self.message = "Choose a track to relink.".into();
            return;
        }
        match std::path::absolute(path) {
            Ok(path) => {
                self.message.clear();
                self.begin(row, path, true);
            }
            Err(e) => self.message = format!("Cannot resolve track location: {e}"),
        }
    }

    fn begin(&mut self, index: usize, path: PathBuf, relink: bool) {
        let (tx, result) = mpsc::sync_channel(1);
        let input = path.clone();
        std::thread::spawn(move || {
            // Fingerprint on the decoder thread, before any row or deck can change.
            // Native targets use little-endian stereo f32. Ignore file tags and paths.
            let _ = tx.send(media::decode(&input).map(|track| {
                use sha2::{Digest, Sha256};
                let mut hash = Sha256::new();
                hash.update(track.rate.to_le_bytes());
                hash.update(bytemuck::cast_slice::<[f32; 2], u8>(&track.samples));
                Decoded {
                    track,
                    digest: hash.finalize().into(),
                }
            }));
        });
        self.job = Some(Job {
            index,
            path,
            relink,
            result,
        });
    }

    pub fn busy(&self) -> bool {
        self.folders.busy()
            || self.job.is_some()
            || !self.imports.is_empty()
            || self.pending.iter().any(Option::is_some)
            || (!self.preparation_paused && !self.queue.is_empty())
    }

    pub(super) fn retire(&self, track: Arc<Track>) {
        // Bounded queue. If the worker falls behind, release locally rather than growing a backlog.
        let _ = self.retire.try_send(track);
    }

    pub fn tick(&mut self) {
        self.audio.poll_recording();
        // The previous frame's UI snapshot has let go of an explicitly unloaded track.
        if let Some(track) = self.unloaded.take() {
            self.retire(track);
        }
        self.poll_folders();
        if !self.imports.is_empty() {
            self.register_batch();
            if self.imports.is_empty() && self.save_error.is_none() {
                self.save();
            }
        }
        self.poll_save();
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
            if let Err(e) = result.and_then(|t| {
                let track = Arc::new(t.track);
                let result = self.complete(job, &track, t.digest);
                self.retire(track);
                result
            }) {
                // A rejected candidate says nothing about a retry of the original path.
                if !is_relink {
                    self.failed.insert(i);
                    for dest in &mut self.pending {
                        if *dest == Some(i) {
                            *dest = None;
                        }
                    }
                }
                self.message = format!("{} · {e}", title(&self.library.rows[i].path));
            }
        }
        if let Some(i) = self.next_row() {
            self.begin(i, self.library.rows[i].path.clone(), false);
        }
        if self.queue.is_empty() && self.imports.is_empty() && !self.folders.busy() {
            self.preparation_paused = false;
        }
    }

    fn complete(&mut self, job: Job, track: &Arc<Track>, digest: [u8; 32]) -> Result<(), String> {
        let i = job.index;
        let seconds = track.samples.len() as f64 / track.rate as f64;
        self.library
            .check_source(i, digest, &track.overview, seconds)?;
        if job.relink {
            let old = self.library.rows[i].path.clone();
            self.library.relink(i, job.path.clone())?;
            self.queue.remove(&i);
            for loaded in &mut self.loaded {
                if loaded.as_ref() == Some(&old) {
                    *loaded = Some(job.path.clone());
                }
            }
        }
        if self.library.rows[i].path != job.path {
            return Err("Track location changed".into());
        }
        let row = &self.library.rows[i];
        let bpm = track.grid.as_ref().map(|g| g.bpm);
        // Keep filtered and sorted results when loading a known track. The PCM
        // fingerprint alone cannot detect retagging or new analysis results.
        if job.relink
            || row.pcm_sha256 != Some(digest)
            || row.seconds != seconds
            || row.key != track.key
            || row.tags != track.tags
            || row.bpm != bpm
            || !row.matches_preview(&track.overview)
        {
            self.library.set_preview(i, &track.overview, seconds);
            let row = self.library.edit_row(i);
            row.pcm_sha256 = Some(digest);
            row.key = track.key.clone();
            row.tags = track.tags.clone();
            row.bpm = bpm;
            if job.relink {
                self.mark_dirty();
            } else {
                self.mark_batch();
            }
        }
        let grid = self.library.rows[i].timing.apply(track);
        self.failed.remove(&i);
        for d in 0..self.count {
            if self.pending[d] != Some(i) {
                continue;
            }
            let seek = self.take_restore_seek(d, i);
            self.pending[d] = None;
            let retired = self.audio.edit(|engine| {
                let deck = &mut engine.decks[d];
                if deck.playing {
                    return None;
                }
                let old = deck.track.take();
                deck.load(Arc::clone(track));
                deck.grid = grid.clone();
                if let Some(seconds) = seek {
                    deck.seek(seconds * track.rate as f64 / track.samples.len() as f64);
                }
                engine.transport_changed();
                Some(old)
            });
            // Release the old PCM outside the mixer lock.
            if let Some(old) = retired {
                if let Some(old) = old {
                    self.retire(old);
                }
                self.loaded[d] = Some(job.path.clone());
                self.session_loaded(d, i);
                self.advance_deck(d);
            } else {
                self.message = "Deck started playing. Load cancelled.".into();
            }
        }
        Ok(())
    }
}
