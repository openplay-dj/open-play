use super::*;
impl Studio {
    pub(super) fn complete(
        &mut self,
        job: Job,
        track: &Arc<Track>,
        digest: [u8; 32],
        level: Option<crate::loudness::Level>,
    ) -> Result<(), String> {
        let i = job.index;
        let seconds = track.samples.len() as f64 / track.rate as f64;
        self.library
            .check_source(i, digest, &track.overview, seconds)?;
        if let Some(revision) = job.relink_revision {
            if self.library.path_revision != revision {
                return Err(
                    "File locations changed during verification. Choose Relink again.".into(),
                );
            }
            let old = self.library.rows[i].path.clone();
            self.library.relink(i, job.path.clone())?;
            self.remove_queued(i);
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
        let tags = track.tags.with_edits_from(&row.tags);
        let bpm = track.grid.as_ref().map(|g| g.bpm);
        // Keep filtered and sorted results when loading a known track. The PCM
        // fingerprint alone cannot detect retagging or new analysis results.
        let settings = self.library.auto_gain;
        if job.relink_revision.is_some()
            || level.is_some()
            || row.pcm_sha256 != Some(digest)
            || row.seconds != seconds
            || row.key != track.key
            || row.tags != tags
            || row.bpm != bpm
            || !row.matches_preview(&track.overview)
        {
            self.library.set_preview(i, &track.overview, seconds);
            let row = self.library.edit_row(i);
            row.pcm_sha256 = Some(digest);
            if let Some(level) = level {
                row.record_level(level, settings);
            }
            row.key = track.key.clone();
            row.tags = tags;
            row.bpm = bpm;
            self.mark_row(i, job.relink_revision.is_none());
        }
        let row = &self.library.rows[i];
        let first_cue = if self.library.play_from_first_cue {
            row.pad_order(false, self.library.chronological_pads)
                .into_iter()
                .find_map(|s| row.cues[s].filter(|&t| (0.0..seconds).contains(&t)))
        } else {
            None
        };
        let gain_db = row.effective_gain(settings);
        let grid = self.library.rows[i].timing.apply(track);
        self.source_status(i, false);
        for d in 0..self.pending.len() {
            let autoplay = d < self.count && self.take_advance(d, i);
            if !autoplay && self.pending[d] != Some(i) {
                continue;
            }
            let restore = self.take_restore_seek(d, i);
            let bank = self.take_bank_load(d, i);
            let seek = restore.or_else(|| self.take_previous_seek(d, i));
            self.pending[d] = None;
            if d >= self.count && restore.is_none() {
                continue;
            }
            let maintain_sync =
                self.library.maintain_sync_on_load && !autoplay && restore.is_none();
            let absolute = self.midi.reload_rate(d, self.pitch[d].hardware_span());
            let retired = self.audio.edit(|engine| {
                let deck = &mut engine.decks[d];
                if deck.playing
                    || (autoplay
                        && (deck.repeat
                            || deck.scratching()
                            || deck.fraction() < 1.
                            || deck.reverse))
                {
                    return None;
                }
                let prior = session::seconds(deck);
                let old = deck.replace_paused(Arc::clone(track), grid.clone(), maintain_sync);
                if !autoplay
                    && seek.is_none()
                    && !deck.synced
                    && let Some(rate) = absolute
                {
                    deck.rate = rate;
                }
                deck.track_gain_db = gain_db;
                if let Some(slot) = bank {
                    deck.repeat = slot.repeat;
                    deck.key_lock = slot.key_lock;
                }
                if let Some(seconds) = seek.or_else(|| bank.map(|slot| slot.start)).or(first_cue) {
                    deck.seek(seconds * track.rate as f64 / track.samples.len() as f64);
                }
                engine.transport_changed();
                Some((old, prior))
            });
            // Release the old PCM outside the mixer lock.
            if let Some((old, prior)) = retired {
                if let Some(old) = old {
                    self.retire(old);
                }
                self.loaded[d] = Some(job.path.clone());
                self.session_loaded(d, i, prior);
                self.midi.reset(d);
                self.advance_deck(d);
                if autoplay {
                    self.act(d, Deck::toggle);
                }
            } else {
                self.message = "Deck changed. Load cancelled.".into();
            }
        }
        Ok(())
    }
}
