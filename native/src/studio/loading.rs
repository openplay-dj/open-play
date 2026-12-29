use super::*;
impl Studio {
    pub fn import(&mut self, paths: Vec<PathBuf>, preload: bool) {
        let mut paths = paths.into_iter();
        if preload {
            for (deck, path) in paths.by_ref().take(self.count).enumerate() {
                let row = self.register(path, self.preparation_epoch);
                self.request(row, deck);
            }
        }
        if paths.len() > 0 {
            self.imports
                .push_back(folders::Batch::files(paths, self.preparation_epoch));
            self.register_batch();
        }
        if self.imports.is_empty() && self.save_error.is_none() {
            self.save();
        }
    }

    fn register(&mut self, path: PathBuf, epoch: u64) -> usize {
        let count = self.library.rows.len();
        let row = self.library.add(path);
        if row == count {
            self.mark_row(row, true);
        }
        if epoch == self.preparation_epoch {
            self.queue_preview(row);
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
            let row = self.register(path, batch.epoch);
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
        self.queue_load(row, deck);
    }

    pub(super) fn queue_load(&mut self, row: usize, deck: usize) -> bool {
        if deck >= self.count || self.audio.edit(|e| e.decks[deck].playing) {
            self.message = "Pause the deck before loading a different track.".into();
            return false;
        }
        self.message.clear();
        self.cancel_restore(deck);
        self.advance_deck(deck);
        self.pending[deck] = Some(row);
        self.active_deck = Some(deck);
        true
    }

    pub(super) fn advance_deck(&mut self, d: usize) {
        self.cancel_autoplay(d);
        self.scratch.forget(d);
        self.audio.edit(|e| {
            e.decks[d].take_natural_end();
            e.decks[d].end_scratch();
            e.decks[d].end_roll();
            e.decks[d].clear_bends();
        });
        self.taps[d] = Default::default();
        self.midi.invalidate(d);
        self.midi.reset_bank(d);
        self.manual[d] = Default::default();
        self.bank_loads[d] = None;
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

    fn next_row(&mut self) -> Option<(usize, Option<analysis::Request>)> {
        // Four explicit deck requests always take priority over background analysis.
        if let Some(row) = self
            .pending
            .iter()
            .flatten()
            .copied()
            .next()
            .or_else(|| (0..self.count).find_map(|d| self.autoplay_pending(d)))
        {
            self.remove_queued(row);
            return Some((row, None));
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
                self.begin(row, path, true, None);
            }
            Err(e) => self.message = format!("Cannot resolve track location: {e}"),
        }
    }

    fn begin(
        &mut self,
        index: usize,
        path: PathBuf,
        relink: bool,
        selection: Option<analysis::Request>,
    ) {
        let (tx, result) = mpsc::sync_channel(1);
        let input = path.clone();
        let phase = self.library.rows[index].phase;
        let background = (!relink && !self.deck_requested(index)).then_some(self.preparation_epoch);
        let selection = selection.or_else(|| {
            background.and_then(|_| {
                self.library
                    .import_analysis
                    .request(&self.library.rows[index])
            })
        });
        let measure_level = selection
            .as_ref()
            .map_or_else(|| self.library.rows[index].level.is_none(), |r| r.level);
        let fields = selection.as_ref().map(|r| (r.tempo, r.key));
        std::thread::spawn(move || {
            // Fingerprint on the decoder thread, before any row or deck can change.
            // Native targets use little-endian stereo f32. Ignore file tags and paths.
            let audio = match fields {
                Some((tempo, key)) => {
                    media::decode_selected(&input, crate::grid::Phase::BassAttack, tempo, key)
                }
                None => media::decode_with(&input, phase).map(|track| (track, None)),
            };
            let _ = tx.send(audio.map(|(track, key_issue)| {
                let digest = media::sample_digest(track.rate, &track.samples);
                Decoded {
                    level: measure_level
                        .then(|| crate::loudness::measure(&track.samples, track.rate))
                        .flatten(),
                    key_issue,
                    track,
                    digest,
                }
            }));
        });
        self.job = Some(Job {
            index,
            path,
            relink,
            selection,
            background,
            result,
        });
    }

    pub fn busy(&self) -> bool {
        self.folders.busy()
            || self.relocation.running()
            || self.autoplay_waiting()
            || self.job.is_some()
            || !self.imports.is_empty()
            || self.pending.iter().any(Option::is_some)
            || !self.refill.is_empty()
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
        self.poll_relocation();
        self.poll_folders();
        if !self.imports.is_empty() {
            self.register_batch();
            if self.imports.is_empty() && self.save_error.is_none() {
                self.save();
            }
        }
        self.refill_previews();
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
            if self.cancelled(&job) && (job.selection.is_some() || !self.deck_requested(i)) {
                // A cancelled worker still owns its slot until it exits. Drop its
                // result off the UI thread, including errors for unavailable media.
                if let Ok(t) = result {
                    self.retire(Arc::new(t.track));
                }
            } else if let Some(request) = job.selection {
                // A partial decode never supplies a deck. A load that arrived
                // mid-analysis takes the next worker slot with all fields.
                self.finish_analysis(i, request, result);
            } else {
                // A deck may have reclaimed this decode after Cancel and Resume.
                // Its foreground request now owns the row, including any error.
                if !is_relink {
                    self.remove_queued(i);
                }
                if let Err(e) = result.and_then(|mut t| {
                    if let Some(key) = self.library.rows[i]
                        .key
                        .as_ref()
                        .filter(|s| crate::key::Key::parse(s).is_some())
                    {
                        t.track.key = Some(key.clone());
                    }
                    let track = Arc::new(t.track);
                    let result = self.complete(job, &track, t.digest, t.level);
                    self.retire(track);
                    result
                }) {
                    // A rejected candidate says nothing about a retry of the original path.
                    if !is_relink {
                        self.failed.insert(i);
                        self.reject_load(i);
                    }
                    self.message = format!("{} · {e}", title(&self.library.rows[i].path));
                }
            }
        }
        if let Some((i, selection)) = self.next_row() {
            if selection
                .as_ref()
                .is_some_and(|request| !self.current_analysis(i, request))
            {
                self.analysis_result(Ok(false));
            } else {
                self.begin(i, self.library.rows[i].path.clone(), false, selection);
            }
        }
        if self.queue.is_empty() && self.imports.is_empty() && !self.folders.busy() {
            self.preparation_paused = false;
        }
    }
}
