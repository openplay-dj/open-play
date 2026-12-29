use super::Studio;

impl Studio {
    // Only a sounding pad owns a release. Shift selects or writes a saved cue.
    pub fn pitch_pad(&mut self, d: usize, pad: usize, shift: i8, select: bool) -> bool {
        if d >= self.count || pad >= 8 || self.pending[d].is_some() || self.held[d] {
            self.message = "Finish loading and release Cue before using Pitch Play.".into();
            return false;
        }
        self.cancel_autoplay(d);
        let Some(row) = self.timing_row(d) else {
            self.message = "Load a track before using Pitch Play.".into();
            return false;
        };
        if select {
            let pad = self.cue_slots(d)[pad];
            if self.library.rows[row].cues[pad].is_none() {
                self.hotcue(d, pad, false);
                if self.library.rows[row].cues[pad].is_none() {
                    return false;
                }
            }
            self.pitch_cue[d] = pad;
            self.message.clear();
            return false;
        }
        let Some(seconds) = self.library.rows[row].cues[self.pitch_cue[d]] else {
            self.message = "Shift-press a Pitch Play pad to select or set a cue.".into();
            return false;
        };
        let result = self.audio.edit(|e| e.pitch_pad(d, seconds, shift));
        self.message = result.err().unwrap_or_default().into();
        if result.is_ok() {
            self.midi.retire_pitch(d);
            self.pitch_play.retire_ui(d);
        }
        result.is_ok()
    }

    pub fn hot_pad(&mut self, d: usize, pad: usize, clear: bool) -> bool {
        if d >= self.count || pad >= 8 || self.pending[d].is_some() || self.held[d] {
            return false;
        }
        let cue = self
            .timing_row(d)
            .and_then(|i| self.library.rows[i].cues[pad]);
        let Some(seconds) = cue.filter(|_| !clear) else {
            self.hotcue(d, pad, clear);
            return false;
        };
        self.cancel_autoplay(d);
        let result = self.audio.edit(|e| e.trigger_pad(d, seconds, None));
        self.message = result.err().unwrap_or_default().into();
        if result.is_ok() {
            self.midi.retire_pitch(d);
            self.pitch_play.retire_ui(d);
        }
        result.is_ok()
    }

    pub fn latch_pitch(&mut self, d: usize) {
        self.edit_transport(|e| {
            if e.decks[d].pitch_audition() {
                e.decks[d].toggle();
                e.transport_changed();
            }
        });
    }
    pub fn release_pitch(&mut self, d: usize) {
        self.audio.edit(|e| {
            e.decks[d].release_pitch();
            e.transport_changed();
        });
    }
}
