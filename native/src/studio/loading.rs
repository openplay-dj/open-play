use super::*;
impl Studio {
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

    pub fn request(&mut self, row: usize, deck: usize) {
        if deck >= self.count || self.audio.edit(|e| e.decks[deck].playing) {
            self.message = "Pause the deck before loading a different track.".into();
            return;
        }
        self.message.clear();
        self.cancel_restore(deck);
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
        self.message.clear();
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

    fn retire(&self, track: Arc<Track>) {
        // Bounded queue. If the worker falls behind, release locally rather than growing a backlog.
        let _ = self.retire.try_send(track);
    }

    pub fn tick(&mut self) {
        // The previous frame's UI snapshot has let go of an explicitly unloaded track.
        if let Some(track) = self.unloaded.take() {
            self.retire(track);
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
                let track = Arc::new(t);
                let result = self.complete(job, &track);
                self.retire(track);
                result
            }) {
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
        }
    }

    fn complete(&mut self, job: Job, track: &Arc<Track>) -> Result<(), String> {
        let i = job.index;
        if job.relink {
            self.library.check_source(
                i,
                &track.overview,
                track.samples.len() as f64 / track.rate as f64,
            )?;
            let old = self.library.rows[i].path.clone();
            self.library.relink(i, job.path.clone())?;
            for loaded in &mut self.loaded {
                if loaded.as_ref() == Some(&old) {
                    *loaded = Some(job.path.clone());
                }
            }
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
        row.key = track.key.clone();
        row.tags = track.tags.clone();
        row.bpm = track.grid.as_ref().map(|g| g.bpm);
        let grid = row.timing.apply(track);
        self.failed.remove(&i);
        self.mark_dirty();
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
                if self.editor.is_some_and(|(idx, _)| idx == d) {
                    self.editor = None;
                }
                self.held[d] = false;
                if self.pads == Some(d) {
                    self.pads = None;
                }
            } else {
                self.message = "Deck started playing. Load cancelled.".into();
            }
        }
        Ok(())
    }
}
