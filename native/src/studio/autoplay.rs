use super::{Deck, Studio};

// Only a live session can arm Autoplay. A background job owns decoded data,
// never permission to start a deck. Manual loads use their own pending slots.
#[derive(Default)]
pub(super) struct Autoplay {
    enabled: bool,
    next: [Option<Advance>; 4],
    claimed: [bool; 4],
}

#[derive(Clone, Copy)]
struct Advance {
    from: usize,
    row: usize,
    epoch: u64,
    from_prepare: bool,
}

impl Studio {
    pub fn autoplay_enabled(&self) -> bool {
        self.autoplay.enabled
    }

    pub fn set_autoplay(&mut self, enabled: bool) {
        self.cancel_advances();
        self.audio.edit(|e| {
            for deck in &mut e.decks {
                deck.take_natural_end();
            }
        });
        self.autoplay.enabled = enabled && !self.audio.failed();
    }

    pub fn autoplay_pending(&self, d: usize) -> Option<usize> {
        self.autoplay.next[d].map(|a| a.row)
    }

    pub fn cancel_autoplay(&mut self, d: usize) {
        // A manual transport action retires any deferred replacement too.
        self.cancel_drop(d);
        self.autoplay.next[d] = None;
    }

    // Deck controls draw before the library polls the renderer for new ends.
    // A held button owns both the queued advance and this frame's end signal.
    pub fn claim_before_autoplay(&mut self, d: usize) {
        self.cancel_autoplay(d);
        self.autoplay.claimed[d] = self.autoplay.enabled;
    }

    pub(crate) fn cancel_advances(&mut self) {
        self.autoplay.claimed.fill(false);
        self.autoplay.next.fill(None);
    }

    pub fn cancel_prepared_advance(&mut self, row: Option<usize>) {
        for pending in &mut self.autoplay.next {
            if pending.is_some_and(|a| a.from_prepare && row.is_none_or(|id| id == a.row)) {
                *pending = None;
            }
        }
    }

    pub fn autoplay_waiting(&self) -> bool {
        self.autoplay.next.iter().any(Option::is_some)
    }

    pub fn autoplay_due(&self, end_seen: bool) -> bool {
        end_seen || self.autoplay.claimed.contains(&true) || self.audio.failed()
    }

    pub fn autoplay_ended(&mut self) -> [Option<usize>; 4] {
        if self.audio.failed() {
            self.set_autoplay(false);
        }
        if !self.autoplay.enabled {
            return [None; 4];
        }
        let claimed = std::mem::take(&mut self.autoplay.claimed);
        let ended = self
            .audio
            .edit(|e| e.decks.each_mut().map(Deck::take_natural_end));
        std::array::from_fn(|d| {
            if ended[d]
                && !claimed[d]
                && d < self.count
                && self.pending[d].is_none()
                && !self.held[d]
            {
                self.timing_row(d)
            } else {
                None
            }
        })
    }

    pub fn advance_autoplay(&mut self, d: usize, from: usize, next: usize, from_prepare: bool) {
        if d >= self.count
            || !self.autoplay.enabled
            || self.audio.failed()
            || self.pending[d].is_some()
            || self.held[d]
            || self.staged_backup.is_some()
            || next >= self.library.rows.len()
            || from == next
            || self.timing_row(d) != Some(from)
        {
            return;
        }
        self.autoplay.next[d] = Some(Advance {
            from,
            row: next,
            epoch: self.deck_epoch[d],
            from_prepare,
        });
    }

    pub(super) fn take_advance(&mut self, d: usize, row: usize) -> bool {
        if self.autoplay_pending(d) != Some(row) {
            return false;
        }
        let Some(a) = self.autoplay.next[d].take() else {
            return false;
        };
        self.autoplay.enabled
            && !self.audio.failed()
            && !self.held[d]
            && self.pending[d].is_none()
            && self.staged_backup.is_none()
            // Prepare can lose a song during decode through Remove, Clear
            // or another deck playing it. Library and crate loads are independent.
            && (!a.from_prepare || self.library.prepared().contains(&row))
            && a.epoch == self.deck_epoch[d]
            && self.timing_row(d) == Some(a.from)
    }

    pub(super) fn reject_load(&mut self, row: usize) {
        for d in 0..4 {
            if self.pending[d] == Some(row) {
                self.pending[d] = None;
            }
            if self.autoplay_pending(d) == Some(row) {
                self.cancel_autoplay(d);
            }
        }
    }
}
