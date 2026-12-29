use super::{Job, Studio};

impl Studio {
    pub(super) fn deck_requested(&self, index: usize) -> bool {
        self.pending.contains(&Some(index))
            || (0..self.count).any(|d| self.autoplay_pending(d) == Some(index))
    }

    pub(super) fn cancelled(&self, job: &Job) -> bool {
        job.background
            .is_some_and(|epoch| epoch != self.preparation_epoch)
    }

    pub(super) fn queue_preview(&mut self, row: usize) {
        if self.library.rows[row].overview.is_empty()
            && self
                .job
                .as_ref()
                .is_none_or(|j| j.index != row || self.cancelled(j))
        {
            self.queue.entry(row).or_default();
        }
    }

    pub fn preparing(&self) -> bool {
        !self.queue.is_empty()
            || !self.refill.is_empty()
            || self.crate_order_busy()
            || self
                .job
                .as_ref()
                .is_some_and(|j| j.background == Some(self.preparation_epoch))
    }

    pub fn cancel_preparation(&mut self) {
        // Old folder scans and partial batches still register every reference.
        // Only their permission to start new background decodes expires.
        self.preparation_epoch = self.preparation_epoch.wrapping_add(1);
        self.refill = 0..0;
        self.queue.clear();
        self.analysis = Default::default();
        self.preparation_paused = false;
        self.message =
            "Preparation cancelled. Registered tracks and completed previews stay in the library."
                .into();
    }

    pub fn prepare_missing(&mut self) {
        self.refill = 0..self.library.rows.len();
        self.preparation_paused = false;
        self.message.clear();
    }

    pub(super) fn refill_previews(&mut self) {
        // Keep a resumed library scan off the frame's hot path. Preparation
        // is opt-in after restart and never walks folders or tests paths here.
        for _ in 0..128 {
            let Some(row) = self.refill.next() else {
                break;
            };
            self.queue_preview(row);
        }
    }
}
