use super::Studio;
use std::thread::{self, JoinHandle};

pub(super) type Writer = JoinHandle<Result<(), String>>;

impl Studio {
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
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
        if self.save_error.is_none() && !self.busy() {
            self.checkpoint(std::time::Instant::now());
            self.save();
        }
    }

    pub fn saving(&self) -> bool {
        self.writer.is_some() || (self.dirty && self.save_error.is_none())
    }

    pub fn save(&mut self) {
        if !self.dirty || self.writer.is_some() {
            return;
        }
        if self.temporary {
            self.dirty = false;
            return;
        }
        // One snapshot in flight. Edits arriving during this write stay dirty.
        let snapshot = self.library.clone();
        match thread::Builder::new()
            .name("open-play-save".into())
            .spawn(move || snapshot.save())
        {
            Ok(job) => {
                self.save_error = None;
                self.writer = Some(job);
                self.dirty = false;
            }
            Err(error) => self.save_error = Some(format!("Cannot start library save: {error}")),
        }
    }

    pub(super) fn flush(&mut self) {
        self.collect_save();
        if self.dirty
            && let Err(error) = self.library.save()
        {
            eprintln!("{error}");
        }
    }
}
