use super::Studio;

impl Studio {
    pub(super) fn editable_pad_row(&self, d: usize, slot: usize) -> Result<usize, String> {
        if d >= self.count || slot >= 8 || self.pending[d].is_some() || self.held[d] {
            return Err("Finish loading or release Cue before editing pads.".into());
        }
        self.timing_row(d)
            .ok_or_else(|| "Load a track first.".into())
    }

    pub fn label_pad(
        &mut self,
        d: usize,
        loops: bool,
        slot: usize,
        name: &str,
        color: Option<[u8; 3]>,
        position: Option<&str>,
    ) -> Result<(), String> {
        let i = self.editable_pad_row(d, slot)?;
        let row = self.library.edit_row(i);
        let time = if let Some(text) = position {
            if loops || row.cues[slot].is_none() {
                return Err("Select an existing hot cue.".into());
            }
            Some(
                text.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|t| (0.0..row.seconds).contains(t))
                    .ok_or("Enter a position in seconds before the end of the track.")?,
            )
        } else {
            None
        };
        row.set_pad_label(loops, slot, name, color)?;
        if let Some(time) = time {
            row.cues[slot] = Some(time);
        }
        self.mark_settings_dirty();
        Ok(())
    }

    pub fn swap_pads(&mut self, d: usize, loops: bool, a: usize, b: usize) -> Result<(), String> {
        let i = self.editable_pad_row(d, a)?;
        if self.library.chronological_pads || b >= 8 {
            return Err("Choose a destination in manual order.".into());
        }
        if a == b {
            return Ok(());
        }
        self.library.edit_row(i).swap_pads(loops, a, b);
        // A selected pad follows its content on every copy of the track.
        for deck in 0..4 {
            if self.timing_row(deck) != Some(i) {
                continue;
            }
            let slot = if loops {
                let Some(slot) = self.manual[deck].slot.as_mut() else {
                    continue;
                };
                slot
            } else {
                &mut self.pitch_cue[deck]
            };
            if *slot == a {
                *slot = b;
            } else if *slot == b {
                *slot = a;
            }
        }
        self.mark_settings_dirty();
        Ok(())
    }

    pub fn cue_slots(&self, d: usize) -> [usize; 8] {
        self.timing_row(d).map_or_else(
            || std::array::from_fn(|i| i),
            |i| self.library.rows[i].pad_order(false, self.library.chronological_pads),
        )
    }
}
