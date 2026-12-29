use super::Studio;

impl Studio {
    pub fn reverse(&mut self, d: usize) {
        if d < self.count {
            self.cancel_autoplay(d);
        }
        if d >= self.count || self.pending[d].is_some() || self.held[d] {
            self.message = "Finish loading or release Cue first.".into();
            return;
        }
        let result = self.audio.edit(|e| e.toggle_reverse(d));
        self.message = result.err().unwrap_or_default().into();
    }

    pub fn jump(&mut self, d: usize, n: i32) {
        self.cancel_autoplay(d);
        let result = self.audio.edit(|e| e.jump_beats(d, n));
        if result.is_ok() {
            self.pending[d] = None;
        }
        self.message = result.err().unwrap_or_default();
    }

    pub fn hotcue(&mut self, d: usize, pad: usize, clear: bool) {
        self.cancel_autoplay(d);
        let Some(i) = self.timing_row(d) else {
            self.message = "Reload the track to edit cues.".into();
            return;
        };
        if self.held[d] || self.pending[d].is_some() {
            self.message = "Finish loading or release Cue first.".into();
            return;
        }
        let row = self.library.edit_row(i);
        if clear {
            if let Err(message) = row.set_pad_label(false, pad, "", None) {
                self.message = message;
                return;
            }
            row.cues[pad] = None;
        } else if let Some(time) = row.cues[pad] {
            let result = self.edit_transport(|e| {
                e.decks[d].recall_hotcue(time)?;
                if e.master_deck == Some(d) {
                    e.unsync(d);
                }
                e.transport_changed();
                Ok::<_, String>(())
            });
            self.message = result.err().unwrap_or_default();
            return;
        } else {
            let time = self.audio.edit(|e| {
                let deck = &e.decks[d];
                let track = deck.track.as_ref()?;
                (deck.position < track.samples.len() as f64)
                    .then_some(deck.cue_position() / track.rate as f64)
            });
            if time.is_none() {
                self.message = "Move inside the track to set a cue.".into();
                return;
            }
            row.cues[pad] = time;
        }
        self.message.clear();
        self.mark_settings_dirty();
    }

    pub fn unload(&mut self, d: usize) {
        let result = self.audio.edit(|e| {
            let prior = super::session::seconds(&e.decks[d]);
            let retired = e.decks[d].unload()?;
            e.unsync(d);
            e.transport_changed();
            Ok::<_, String>((retired, prior))
        });
        let (retired, prior) = match result {
            Ok(t) => t,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        if retired.is_some() && d < self.count {
            self.active_deck = Some(d);
        }
        self.unloaded = retired;
        self.midi.reset(d);
        self.advance_deck(d);
        self.session_unloaded(d, prior);
        self.loaded[d] = None;
        self.pending[d] = None;
        self.message.clear();
    }
}

impl Studio {
    pub fn edit_loop(
        &mut self,
        d: usize,
        action: impl FnOnce(&mut super::Deck) -> Result<(), String>,
    ) {
        if self.pending[d].is_some() || self.held[d] {
            self.message = "Finish loading or release Cue before changing the loop.".into();
            return;
        }
        self.cancel_autoplay(d);
        let result = self.audio.edit(|engine| {
            action(&mut engine.decks[d])?;
            engine.transport_changed();
            Ok::<_, String>(())
        });
        self.message = result.err().unwrap_or_default();
    }

    pub fn saved_loop(&mut self, d: usize, pad: usize, clear: bool) {
        self.cancel_autoplay(d);
        let Some(i) = self.timing_row(d) else { return };
        if self.pending[d].is_some() || self.held[d] {
            self.message = "Finish loading or release Cue before changing the loop.".into();
            return;
        }
        let row = self.library.edit_row(i);
        if clear {
            if let Err(message) = row.set_pad_label(true, pad, "", None) {
                self.message = message;
                return;
            }
            row.loops[pad] = None;
        } else if let Some([start, end]) = row.loops[pad] {
            self.edit_loop(d, |deck| deck.recall_loop(start, end));
            return;
        } else {
            let range = self.audio.edit(|e| {
                let deck = &e.decks[d];
                let rate = deck.track.as_ref()?.rate as f64;
                let (a, b) = deck.loop_range()?;
                Some([a / rate, b / rate])
            });
            let Some(range) = range else {
                self.message = "Set a loop before saving it.".into();
                return;
            };
            row.loops[pad] = Some(range);
        }
        self.mark_settings_dirty();
        self.message.clear();
    }
}

impl Studio {
    pub fn set_instant_doubles(&mut self, enabled: bool) {
        self.library.instant_doubles = enabled;
        self.dirty = true;
    }

    // Only explicit library actions can opt into copying another deck's transport.
    // Startup, file imports, Retry and session restore always load at their own position.
    pub fn load_from_library(&mut self, row: usize, dest: usize) {
        if row >= self.library.rows.len() || dest >= self.count {
            return;
        }
        if self.library.instant_doubles
            && let Some(src) = self.matching_source(dest, Some(row))
        {
            self.copy_deck(src, dest);
        } else {
            self.request(row, dest);
        }
    }

    pub fn double_source(&self, dest: usize) -> Option<usize> {
        self.matching_source(dest, None)
    }

    fn matching_source(&self, dest: usize, row: Option<usize>) -> Option<usize> {
        if dest >= self.count || self.missing_assignment(dest).is_some() {
            return None;
        }
        let paired = dest ^ 1;
        std::iter::once(paired)
            .chain((0..self.count).filter(|&i| i != paired))
            .find(|&src| {
                src != dest
                    && self.loaded[src].is_some()
                    && row.is_none_or(|id| self.timing_row(src) == Some(id))
            })
    }

    pub fn double(&mut self, dest: usize) {
        if let Some(src) = self.double_source(dest) {
            self.copy_deck(src, dest);
        }
    }

    fn copy_deck(&mut self, src: usize, dest: usize) {
        if [src, dest]
            .into_iter()
            .any(|d| self.pending[d].is_some() || self.held[d])
        {
            self.message = "Finish loading or release Cue first.".into();
            return;
        }
        let Some(row) = self.timing_row(src) else {
            return;
        };
        let result = self.audio.edit(|e| {
            let prior = super::session::seconds(&e.decks[dest]);
            e.double(src, dest).map(|old| (old, prior))
        });
        let (old, prior) = match result {
            Ok(change) => change,
            Err(reason) => {
                self.message = reason.into();
                return;
            }
        };
        if let Some(track) = old {
            self.retire(track);
        }
        self.active_deck = Some(dest);
        self.midi.reset(dest);
        self.advance_deck(dest);
        self.loaded[dest] = self.loaded[src].clone();
        self.session_loaded(dest, row, prior);
        self.message = "Double ready. Unmute the new channel to bring it in.".into();
    }
}
