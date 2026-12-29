use super::Studio;
use std::thread::{self, JoinHandle};

pub(super) type Writer = JoinHandle<Result<(), String>>;

#[derive(PartialEq, Eq)]
pub(crate) enum Quit {
    Open,
    Saving,
    Ready,
}

impl Studio {
    pub(crate) fn request_quit(&mut self) {
        self.capture_session();
        self.quit = Quit::Saving;
    }

    pub(crate) fn poll_quit(&mut self) {
        if self.quit != Quit::Saving || self.writer.is_some() {
            return;
        }
        if !self.temporary {
            if self.registering() || self.save_error.is_some() {
                return;
            }
            if self.dirty || self.batch_dirty {
                self.save();
                return;
            }
        }
        self.quit = Quit::Ready;
    }

    // A cue, saved loop or preference changes the file, but no browser sort key.
    pub fn mark_settings_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn mark_dirty(&mut self) {
        self.mark_settings_dirty();
        self.generation = self.generation.wrapping_add(1);
    }

    pub(super) fn mark_batch(&mut self) {
        self.batch_dirty = true;
        self.generation = self.generation.wrapping_add(1);
    }

    // Only the most recent change is retained. A skipped generation forces
    // a full query, including when a crate edit intervenes during an import.
    pub(crate) fn mark_row(&mut self, row: usize, batch: bool) {
        if batch {
            self.mark_batch();
        } else {
            self.mark_dirty();
        }
        self.changed_row = Some((self.generation, row));
    }

    fn collect_save(&mut self) {
        if let Some(job) = self.writer.take() {
            let result = job
                .join()
                .unwrap_or_else(|_| Err("Library writer stopped".into()));
            self.save_error = result.err();
            self.dirty |= self.save_error.is_some();
        }
    }

    pub(super) fn poll_save(&mut self) {
        if self.writer.as_ref().is_some_and(Writer::is_finished) {
            self.collect_save();
        }
        if self.save_error.is_some() {
            return;
        }
        let now = std::time::Instant::now();
        self.checkpoint(now);
        // Never wait for the entire analysis queue to commit a user edit.
        let gain_ready = !self.gain_pointer_down
            && self
                .gain_changed
                .is_some_and(|t| now.duration_since(t).as_millis() >= 250);
        let overdue = now.duration_since(self.last_write) >= super::session::CHECKPOINT_INTERVAL;
        let batch_ready = (self.gain_changed.is_none() && !self.busy())
            || (overdue && !(self.gain_pointer_down && self.gain_changed.is_some()));
        if self.dirty || (self.batch_dirty && (gain_ready || batch_ready)) {
            self.save();
        }
    }

    pub fn saving(&self) -> bool {
        self.writer.is_some() || ((self.dirty || self.batch_dirty) && self.save_error.is_none())
    }

    pub fn save(&mut self) {
        if !self.dirty && !self.batch_dirty {
            return;
        }
        if self.writer.is_some() {
            self.dirty = true;
            return;
        }
        self.gain_changed = None;
        if self.temporary {
            self.dirty = false;
            self.batch_dirty = false;
            return;
        }
        // One snapshot in flight. Edits arriving during this write stay dirty.
        let write = self.library.save_task();
        match thread::Builder::new()
            .name("open-play-save".into())
            .spawn(write)
        {
            Ok(job) => {
                self.save_error = None;
                self.writer = Some(job);
                self.saved_selection = self.library.selected_row;
                self.last_write = std::time::Instant::now();
                self.batch_dirty = false;
                self.dirty = false;
            }
            Err(error) => self.save_error = Some(format!("Cannot start library save: {error}")),
        }
    }

    pub(super) fn flush(&mut self) {
        self.collect_save();
        if (self.dirty || self.batch_dirty)
            && let Err(error) = self.library.save()
        {
            eprintln!("{error}");
        }
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        if thread::panicking() || self.audio.mixer_poisoned() {
            // Join any committed snapshot, but never checkpoint a half-applied edit.
            self.collect_save();
            return;
        }
        // The window already committed its final snapshot or the user explicitly
        // discarded it. A second capture here could overwrite that choice.
        if self.quit == Quit::Ready {
            self.stop_all();
            self.collect_save();
            return;
        }
        self.capture_session();
        self.stop_all();
        // Finish accepted paths on a normal quit, without starting new decodes.
        if !self.temporary && self.registering() {
            for mut batch in self.imports.drain(..) {
                while let Some(path) = batch.paths.next() {
                    let row = self.library.add(path);
                    batch.accepted(row);
                }
                batch.finish(&mut self.library);
            }
            self.dirty = true;
        }
        self.flush();
    }
}
