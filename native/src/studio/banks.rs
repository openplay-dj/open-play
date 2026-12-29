use super::Studio;
use crate::library::ScratchSlot;

// Capture the slot on press. The same row can be assigned with different
// settings on multiple decks while one decode is in flight.
#[derive(Clone, Copy)]
pub(super) struct Load {
    row: usize,
    pub(super) start: f64,
    pub(super) repeat: bool,
    pub(super) key_lock: bool,
}

impl Studio {
    pub fn set_scratch_slot(&mut self, pad: usize, slot: ScratchSlot) {
        if self.staged_backup.is_some() {
            self.message = "Finish restoring the library before editing Scratch Banks.".into();
            return;
        }
        if slot.row.is_some_and(|r| r >= self.library.rows.len())
            || slot.cue.is_some_and(|n| n >= 8)
        {
            self.message = "Choose a library track and a valid cue.".into();
            return;
        }
        let Some(target) = self
            .library
            .scratch_banks
            .get_mut(self.scratch_bank)
            .and_then(|b| b.get_mut(pad))
        else {
            return;
        };
        if *target != slot {
            *target = slot;
            self.mark_settings_dirty();
            self.message.clear();
        }
    }

    pub fn trigger_scratch(&mut self, d: usize, pad: usize, previous: bool) {
        if let Err(message) = self.request_slot(d, pad, previous) {
            self.message = message.into();
        }
    }

    fn request_slot(&mut self, d: usize, pad: usize, previous: bool) -> Result<(), &'static str> {
        if d >= self.count || self.staged_backup.is_some() {
            return Err("Choose a visible deck after finishing the library restore.");
        }
        let slot = self
            .library
            .scratch_banks
            .get(self.scratch_bank)
            .and_then(|b| b.get(pad))
            .ok_or("Choose a Scratch Bank slot.")?;
        let row = slot.row.ok_or("Assign a track to this slot first.")?;
        if self.held[d] || self.audio.edit(|e| e.decks[d].scratching()) {
            return Err("Release Cue and the platter before changing tracks.");
        }
        if previous {
            self.previous(d);
            return Ok(());
        }
        let source = self
            .library
            .rows
            .get(row)
            .ok_or("Scratch Bank track unavailable.")?;
        let start = slot.cue.and_then(|n| source.cues[n]).unwrap_or(0.);
        let load = Load {
            row,
            start,
            repeat: slot.repeat,
            key_lock: slot.key_lock,
        };
        if self.queue_load(row, d) {
            self.bank_loads[d] = Some(load);
        }
        Ok(())
    }

    pub(super) fn take_bank_load(&mut self, d: usize, row: usize) -> Option<Load> {
        // advance_deck clears the snapshot even for a request for the same row.
        // A cancelled load cannot leak its settings into autoplay.
        self.bank_loads[d]
            .take()
            .filter(|load| load.row == row && self.pending[d] == Some(row))
    }
}
