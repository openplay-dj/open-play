use super::{Midi, Studio};

pub(super) struct Bank {
    pitch: Option<u8>,
    roll: Option<u8>,
    jump: f64,
    edge: Option<(bool, [f64; 2])>,
}

impl Default for Bank {
    fn default() -> Self {
        Self {
            pitch: None,
            roll: None,
            jump: 4.,
            edge: None,
        }
    }
}

impl Bank {
    pub(super) fn release_controls(&mut self) {
        self.pitch = None;
        self.roll = None;
        self.edge = None;
    }
}

impl Midi {
    pub(in crate::studio) fn reset_bank(&mut self, d: usize) {
        self.pads[d] = Bank::default();
    }

    pub(crate) fn retire_pitch(&mut self, d: usize) {
        self.pads[d].pitch = None;
    }
    pub(crate) fn retire_roll(&mut self, d: usize) {
        self.pads[d].roll = None;
    }
    pub(in crate::studio) fn clear_loop_edit(&mut self, d: usize) {
        self.pads[d].edge = None;
    }
}

impl Studio {
    pub(super) fn drop_pads(&mut self) {
        for d in 0..4 {
            for note in [self.midi.pads[d].pitch, self.midi.pads[d].roll]
                .into_iter()
                .flatten()
            {
                self.release_midi_pad(d, note);
            }
        }
    }

    pub(super) fn release_midi_pad(&mut self, d: usize, note: u8) {
        if self.midi.pads[d].pitch == Some(note) {
            self.midi.retire_pitch(d);
            self.release_pitch(d);
        }
        if self.midi.pads[d].roll == Some(note) {
            self.midi.retire_roll(d);
            self.audio.edit(|e| {
                let deck = &mut e.decks[d];
                if !deck.slip_loop() {
                    deck.end_roll();
                }
            });
        }
    }

    pub(super) fn press_midi_pad(&mut self, d: usize, note: u8) -> Result<(), String> {
        if self.held[d] {
            return Err("Release Cue before pressing a pad.".into());
        }
        let pad = usize::from(note & 7);
        let bank = note & !7;
        if bank != 0x60 {
            self.midi.pads[d].edge = None;
        }
        match bank {
            0 | 8 | 0x40 | 0x48 => {
                let triggered = if bank < 0x40 {
                    self.hot_pad(d, self.cue_slots(d)[pad], bank == 8)
                } else {
                    self.pitch_pad(d, pad, self.pitch_play.shift(d, pad), bank == 0x48)
                };
                if triggered {
                    self.midi.pads[d].pitch = Some(note);
                }
            }
            0x10 | 0x50 if pad >= 4 && !self.midi.full_loop_pads => {
                let jump = self.midi.pads[d].jump;
                if pad == 5 || pad == 6 {
                    let next = (jump * if pad == 5 { 0.5 } else { 2. }).clamp(0.03125, 128.);
                    self.midi.pads[d].jump = next;
                    self.message =
                        format!("Deck {} · Beat Jump {next} beats", (b'A' + d as u8) as char);
                } else {
                    self.cancel_autoplay(d);
                    self.edit_transport(|e| e.jump_pad(d, if pad == 4 { -jump } else { jump }))?;
                }
            }
            0x10 => {
                let beats = self.rolls.beats(d, pad);
                self.edit_loop(d, |deck| deck.auto_pad(beats));
            }
            0x50 => {
                let beats = self.rolls.beats(d, pad);
                self.audio.edit(|e| e.decks[d].begin_roll(beats))?;
                self.rolls.retire_ui(d);
                self.midi.pads[d].roll = Some(note);
            }
            0x60 if pad < 2 => self.loop_marker(d, pad == 0),
            0x60 => self.manual_pad(d, pad)?,
            0x70 | 0x78 => self.trigger_scratch(d, pad, bank == 0x78),
            _ => return Err("Unknown pad.".into()),
        }
        Ok(())
    }

    // In and Out select a jog edge when the loop is already running.
    // The controller buttons, manual pads and keyboard share the same latch.
    pub fn loop_marker(&mut self, d: usize, start: bool) {
        if self.held[d] || self.pending[d].is_some() {
            self.message = "Finish loading or release Cue before changing the loop.".into();
            return;
        }
        let Some(span) = self.current_span(d) else {
            self.edit_loop(
                d,
                if start {
                    crate::engine::Deck::loop_in
                } else {
                    crate::engine::Deck::loop_out
                },
            );
            return;
        };
        let editing = &mut self.midi.pads[d].edge;
        *editing = (*editing != Some((start, span))).then_some((start, span));
        self.message = match *editing {
            Some((true, _)) => "Turn jog to adjust Loop In.",
            Some((false, _)) => "Turn jog to adjust Loop Out.",
            None => "Loop edit off.",
        }
        .into();
    }

    pub(super) fn editing_loop(&mut self, d: usize) -> bool {
        let Some((_, span)) = self.midi.pads[d].edge else {
            return false;
        };
        if self.current_span(d) == Some(span) {
            return true;
        }
        self.midi.clear_loop_edit(d);
        false
    }

    pub(super) fn turn_loop_edge(&mut self, d: usize, delta: i32) -> bool {
        if !self.editing_loop(d) {
            return false;
        }
        let Some((edge, _)) = self.midi.pads[d].edge.take() else {
            return false;
        };
        self.edit_loop(d, |deck| deck.jog_loop(edge, delta));
        self.midi.pads[d].edge = self.current_span(d).map(|updated| (edge, updated));
        true
    }
}
