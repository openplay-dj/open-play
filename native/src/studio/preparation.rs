use super::{Job, Studio, analysis};

impl Studio {
    pub(super) fn deck_requested(&self, index: usize) -> bool {
        self.pending.contains(&Some(index))
            || (0..self.count).any(|d| self.autoplay_pending(d) == Some(index))
    }

    pub(super) fn cancelled(&self, job: &Job) -> bool {
        job.background
            .is_some_and(|epoch| epoch != self.preparation_epoch)
    }

    pub(super) fn queue_import(&mut self, row: usize) {
        // Re-importing after reconnect must verify a failed source even when
        // its cached waveform survived. Keep the error until decoding succeeds.
        if self.failed.contains(&row) || self.library.rows[row].overview.is_empty() {
            self.queue_preparation(row);
        }
    }

    fn queue_preparation(&mut self, row: usize) {
        if self
            .job
            .as_ref()
            .is_none_or(|j| j.index != row || self.cancelled(j))
        {
            self.queue.entry(row).or_default();
        }
    }

    pub(super) fn next_row(&mut self) -> Option<(usize, Option<analysis::Request>)> {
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
        if let Some(row) = self.preview_priority.pop_first() {
            return self.queue.remove_entry(&row);
        }
        if self.preparation_paused {
            return None;
        }
        if let Some(row) = self.visible_preview.take()
            && matches!(self.queue.get(&row), Some(None))
        {
            return self.queue.remove_entry(&row);
        }
        self.queue.pop_first()
    }

    // A view change is only a scheduling hint. It must never register files,
    // start a cancelled batch or reorder the user's explicit analysis requests.
    pub fn prefer_visible_preview(&mut self, mut visible: impl Iterator<Item = usize>) {
        self.visible_preview =
            if self.library.hide_library_waves || self.queue.is_empty() || self.analyzing() {
                None
            } else {
                visible.find(|row| matches!(self.queue.get(row), Some(None)))
            };
    }

    pub fn preview_queued(&self, row: usize) -> bool {
        self.preview_priority.contains(&row)
            || (!self.preparation_paused && self.queue.contains_key(&row))
    }

    pub fn preview_pending(&self, row: usize) -> bool {
        self.preview_queued(row)
            || self
                .job
                .as_ref()
                .is_some_and(|job| job.index == row && !self.cancelled(job))
            || self.deck_requested(row)
    }

    pub fn request_preview(&mut self, row: usize) {
        let Some(track) = self.library.rows.get(row) else {
            return;
        };
        if (!track.overview.is_empty() && !self.failed.contains(&row)) || self.preview_pending(row)
        {
            return;
        }
        // Keep any selected analysis fields. Promote only this row through
        // a paused batch, leaving the cached waveform intact until verified.
        self.queue.entry(row).or_default();
        self.preview_priority.insert(row);
        self.message.clear();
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
        self.preview_priority.clear();
        self.visible_preview = None;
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
            if self.library.rows[row].overview.is_empty() {
                self.queue_preparation(row);
            }
        }
    }
}
