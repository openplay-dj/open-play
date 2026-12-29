use super::Studio;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    row: usize,
    seconds: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    // Older snapshots only implied a layout from the assigned decks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    four_decks: Option<bool>,
    decks: [Option<Assignment>; 4],
}

impl Session {
    // Older duration metadata may round up to a millisecond beyond the
    // decoded end. Only a source accepted by the identity check reaches here.
    pub(crate) fn clamp_position(&mut self, row: usize, duration: f64) {
        for saved in self.decks.iter_mut().flatten() {
            if saved.row == row && saved.seconds > duration {
                saved.seconds = duration;
            }
        }
    }

    pub(crate) fn valid(&self, rows: &[std::sync::Arc<crate::library::Row>]) -> bool {
        self.decks.iter().flatten().all(|a| {
            (0.0..=86400.).contains(&a.seconds)
                && rows
                    .get(a.row)
                    .is_some_and(|row| a.seconds <= row.seconds + 1e-6)
        })
    }
}

#[derive(Default)]
pub(super) struct SessionLoad {
    // Rows are append-only. Keep their identities even if the path is relinked.
    loaded: [Option<usize>; 4],
    seeks: Session,
    unresolved: [bool; 4],
    checked_at: Option<Instant>,
}

impl Studio {
    pub fn has_session(&self) -> bool {
        let session = &self.library.session;
        session.decks.iter().any(Option::is_some) && session.valid(&self.library.rows)
    }

    pub(super) fn checkpoint(&mut self, now: Instant) {
        // A pending load can fail or be cancelled without resetting checked_at.
        // Leave the first settled checkpoint due until all requests resolve.
        if self.temporary
            || self.pending.iter().any(Option::is_some)
            || self.held.contains(&true)
            || self
                .session_load
                .checked_at
                .is_some_and(|t| now.saturating_duration_since(t) < CHECKPOINT_INTERVAL)
        {
            return;
        }
        self.session_load.checked_at = Some(now);
        self.capture_session();
    }

    // Call before stop_all clears pending requests on clean shutdown.
    pub fn capture_session(&mut self) {
        if let Some(saved) = self.current_session()
            && self.library.session != saved
        {
            self.library.session = saved;
            // Deck positions do not invalidate the filtered and sorted library.
            self.dirty = true;
        }
    }

    pub(super) fn current_session(&self) -> Option<Session> {
        if std::thread::panicking()
            || self.held.contains(&true)
            || self.loaded.iter().all(Option::is_none)
            || self.pending.iter().any(Option::is_some)
        {
            return None;
        }
        let positions = self.audio.edit(|engine| {
            engine.decks.each_ref().map(|deck| {
                let track = deck.track.as_ref()?;
                Some(deck.checkpoint_position() / track.rate as f64)
            })
        });
        let mut saved = Session {
            four_decks: Some(self.count == 4),
            ..Default::default()
        };
        for (deck, position) in positions.into_iter().enumerate() {
            match (&self.loaded[deck], self.session_load.loaded[deck], position) {
                // Keep an offline deck's last assignment while the other decks advance.
                (None, None, None) if self.session_load.unresolved[deck] => {
                    saved.decks[deck] = self.library.session.decks[deck];
                }
                (None, None, None) => {}
                (Some(_), Some(row), Some(seconds))
                    if row < self.library.rows.len() && (0.0..=86400.).contains(&seconds) =>
                {
                    saved.decks[deck] = Some(Assignment { row, seconds });
                }
                _ => return None,
            }
        }
        Some(saved)
    }

    pub fn restore_session(&mut self) {
        if !self.has_session() {
            self.message = "No valid session to restore.".into();
            return;
        }
        if self.loaded.iter().any(Option::is_some)
            || self.pending.iter().any(Option::is_some)
            || self.busy()
        {
            self.message = "Restore requires empty decks and no pending loads.".into();
            return;
        }
        let Session { four_decks, decks } = self.library.session;
        let four =
            four_decks.unwrap_or_else(|| self.count == 4 || decks[2..].iter().any(Option::is_some));
        self.set_count(if four { 4 } else { 2 });
        for (deck, saved) in decks.into_iter().enumerate() {
            if let Some(a) = saved {
                // All slots are empty. Restore may also preload hidden C/D paused.
                self.advance_deck(deck);
                self.pending[deck] = Some(a.row);
                self.session_load.seeks.decks[deck] = saved;
                self.session_load.unresolved[deck] = true;
            }
        }
    }

    pub(super) fn cancel_hidden_loads(&mut self) {
        for deck in 2..4 {
            if self.session_load.seeks.decks[deck].map(|s| s.row) != self.pending[deck] {
                self.pending[deck] = None;
            }
        }
    }

    pub fn missing_assignment(&self, deck: usize) -> Option<usize> {
        if deck >= self.count || self.pending[deck].is_some() || self.loaded[deck].is_some() {
            return None;
        }
        // A failed manual load cancels its seek, not the last complete assignment.
        self.library.session.decks[deck]
            .filter(|_| self.session_load.unresolved[deck])
            .map(|saved| saved.row)
    }

    pub fn retry_restore(&mut self, deck: usize) {
        if let Some(row) = self.missing_assignment(deck) {
            let saved = self.library.session.decks[deck];
            self.request(row, deck);
            self.session_load.seeks.decks[deck] = saved;
        }
    }

    // Even a manual request for the same row supersedes its saved seek.
    pub(super) fn cancel_restore(&mut self, deck: usize) {
        self.session_load.seeks.decks[deck] = None;
    }

    pub(super) fn take_restore_seek(&mut self, deck: usize, row: usize) -> Option<f64> {
        if self.pending[deck] != Some(row) || self.loaded[deck].is_some() {
            return None;
        }
        let saved = self.session_load.seeks.decks[deck].take()?;
        (saved.row == row).then_some(saved.seconds)
    }

    pub(super) fn session_unloaded(&mut self, deck: usize) {
        self.cancel_restore(deck);
        // Empty startup preserves the last set. Explicit Unload removes just this slot.
        if self.session_load.loaded[deck].is_some()
            && self.library.session.decks[deck].take().is_some()
        {
            self.dirty = true;
        }
        self.session_load.checked_at = None;
        self.session_load.loaded[deck] = None;
        self.session_load.unresolved[deck] = false;
    }

    pub(super) fn session_loaded(&mut self, deck: usize, row: usize) {
        self.session_load.checked_at = None;
        self.session_load.loaded[deck] = Some(row);
        self.session_load.unresolved[deck] = false;
    }
}
