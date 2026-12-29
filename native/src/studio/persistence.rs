use super::Studio;
use std::thread::{self, JoinHandle};

pub(super) type Writer = JoinHandle<Result<(), String>>;

impl Studio {
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.generation = self.generation.wrapping_add(1);
    }

    pub(super) fn mark_batch(&mut self) {
        self.batch_dirty = true;
        self.generation = self.generation.wrapping_add(1);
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
        if self.dirty
            || (self.batch_dirty
                && (!self.busy()
                    || now.duration_since(self.last_write) >= super::session::CHECKPOINT_INTERVAL))
        {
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
