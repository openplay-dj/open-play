use super::{Deck, Studio};

#[derive(Default)]
pub(super) struct Memory {
    pub(super) slot: Option<usize>,
    last: Option<[f64; 2]>,
}

fn span(deck: &Deck) -> Option<[f64; 2]> {
    let rate = f64::from(deck.track.as_ref()?.rate);
    let (a, b) = deck.loop_range()?;
    Some([a / rate, b / rate])
}

impl Memory {
    pub(super) fn refresh_span(&mut self, deck: &Deck) {
        if let Some(active) = span(deck) {
            self.last = Some(active);
        }
    }
}

impl Studio {
    pub(super) fn current_span(&self, d: usize) -> Option<[f64; 2]> {
        self.audio.edit(|e| span(&e.decks[d]))
    }

    fn apply_loop(
        &mut self,
        d: usize,
        action: impl FnOnce(&mut Deck) -> Result<(), String>,
    ) -> Result<(), String> {
        self.apply_with_clock(d, |deck, _| action(deck))
    }

    pub fn edit_slice_loop(&mut self, d: usize, domain: u8) {
        if let Err(message) =
            self.apply_with_clock(d, |deck, master| deck.toggle_slice_loop(domain, master))
        {
            self.message = message;
        }
    }

    fn apply_with_clock(
        &mut self,
        d: usize,
        action: impl FnOnce(&mut Deck, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.pending[d].is_some() || self.held[d] {
            return Err("Finish loading or release Cue before changing the loop.".into());
        }
        self.cancel_autoplay(d);
        let last = self.audio.edit(|engine| {
            let deck = &mut engine.decks[d];
            let before = span(deck);
            action(deck, engine.master_deck == Some(d))?;
            let last = if deck.pending_loop_in().is_some() {
                None
            } else {
                span(deck).or(before)
            };
            engine.transport_changed();
            Ok::<_, String>(last)
        })?;
        self.manual[d].last = last;
        self.midi.clear_loop_edit(d);
        self.message.clear();
        Ok(())
    }

    pub fn edit_loop(&mut self, d: usize, action: impl FnOnce(&mut Deck) -> Result<(), String>) {
        if let Err(message) = self.apply_loop(d, action) {
            self.message = message;
        }
    }

    pub fn saved_loop(&mut self, d: usize, pad: usize, clear: bool) {
        if let Err(message) = self.use_slot(d, pad, clear) {
            self.message = message;
        }
    }

    fn use_slot(&mut self, d: usize, pad: usize, clear: bool) -> Result<(), String> {
        let i = self.editable_pad_row(d, pad)?;
        self.cancel_autoplay(d);
        if clear {
            let row = self.library.edit_row(i);
            row.set_pad_label(true, pad, "", None)?;
            row.loops[pad] = None;
            self.mark_settings_dirty();
        } else if let Some([a, b]) = self.library.rows[i].loops[pad] {
            self.apply_loop(d, |deck| deck.recall_loop(a, b))?;
        } else {
            let range = self
                .current_span(d)
                .or(self.manual[d].last)
                .ok_or("Set a loop before saving it.")?;
            self.library.edit_row(i).loops[pad] = Some(range);
            self.midi.clear_loop_edit(d);
            self.mark_settings_dirty();
        }
        if !clear {
            self.manual[d].slot = Some(pad);
        }
        self.message.clear();
        Ok(())
    }

    // Keep targeting the same stored loop when editing its start changes its display order.
    pub fn loop_save_target(&self, d: usize) -> Option<(usize, usize)> {
        let row = &self.library.rows[self.timing_row(d)?];
        let order = row.pad_order(true, self.library.chronological_pads);
        let slot = self.manual[d].slot.unwrap_or(order[0]);
        Some((slot, order.iter().position(|&s| s == slot)?))
    }

    pub fn save_selected_loop(&mut self, d: usize) {
        if let Err(message) = self.manual_pad(d, 6) {
            self.message = message;
        }
    }

    pub fn can_reloop(&self, d: usize) -> bool {
        self.manual[d].last.is_some()
    }

    pub fn reloop(&mut self, d: usize) {
        if let Err(message) = self.manual_pad(d, 3) {
            self.message = message;
        }
    }

    pub(super) fn manual_pad(&mut self, d: usize, pad: usize) -> Result<(), String> {
        let active = self.current_span(d);
        let last = active.or(self.manual[d].last);
        self.midi.clear_loop_edit(d);
        match pad {
            2 if active.is_some() => self.apply_loop(d, Deck::toggle_loop)?,
            2 | 3 => {
                let [a, b] = last.ok_or("Set a loop first.")?;
                if pad == 2 {
                    self.apply_loop(d, |deck| deck.enable_loop(a, b))?;
                } else {
                    self.apply_loop(d, |deck| deck.recall_loop(a, b))?;
                }
            }
            4 | 5 => {
                let row = self.editable_pad_row(d, pad)?;
                let track = &self.library.rows[row];
                let order = track.pad_order(true, self.library.chronological_pads);
                let current = order
                    .iter()
                    .position(|&s| Some(s) == self.manual[d].slot)
                    .unwrap_or(0);
                let next = if pad == 4 {
                    current.saturating_sub(1)
                } else {
                    (current + 1).min(7)
                };
                let slot = order[next];
                let saved = track.loops[slot];
                // Commit the selection only if the active loop accepted its bounds.
                if let Some([a, b]) = saved
                    && active.is_some()
                {
                    self.apply_loop(d, |deck| deck.enable_loop(a, b))?;
                }
                self.manual[d] = Memory {
                    slot: Some(slot),
                    last: saved.or(last),
                };
                self.message = format!(
                    "Loop slot {} · {}",
                    next + 1,
                    if saved.is_some() { "saved" } else { "empty" }
                );
            }
            6 => {
                let range = last.ok_or("Set a loop before saving it.")?;
                let row = self.editable_pad_row(d, pad)?;
                let (slot, _) = self
                    .loop_save_target(d)
                    .ok_or("Select a loop slot first.")?;
                self.library.edit_row(row).loops[slot] = Some(range);
                self.manual[d].slot = Some(slot);
                self.mark_settings_dirty();
                let order = self.library.rows[row].pad_order(true, self.library.chronological_pads);
                let visible = order.iter().position(|&s| s == slot).unwrap_or(slot);
                self.message = format!("Loop saved to slot {}", visible + 1);
            }
            _ => return Err("Unknown manual loop action.".into()),
        }
        Ok(())
    }
}
