use super::{Midi, Studio};
use crate::engine::Deck;

pub(super) struct Bank {
    pitch: Option<u8>,
    roll: Option<u8>,
    jump: f64,
    slot: usize,
    last: Option<[f64; 2]>,
    edge: Option<bool>,
}

impl Default for Bank {
    fn default() -> Self {
        Self {
            pitch: None,
            roll: None,
            jump: 4.,
            slot: 0,
            last: None,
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
    pub(super) fn editing_loop(&self, d: usize) -> bool {
        self.pads[d].edge.is_some()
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
            0x60 => self.manual_pad(d, pad)?,
            _ => return Err("Unknown pad.".into()),
        }
        Ok(())
    }

    fn current_span(&self, d: usize) -> Option<[f64; 2]> {
        self.audio.edit(|e| {
            let deck = &e.decks[d];
            let rate = f64::from(deck.track.as_ref()?.rate);
            let (a, b) = deck.loop_range()?;
            Some([a / rate, b / rate])
        })
    }

    fn manual_pad(&mut self, d: usize, pad: usize) -> Result<(), String> {
        let active = self.current_span(d);
        let bank = &mut self.midi.pads[d];
        let editing = bank.edge.take();
        if let Some(span) = active {
            bank.last = Some(span);
        }
        match pad {
            0 | 1 if active.is_some() => {
                let edge = pad == 0;
                bank.edge = (editing != Some(edge)).then_some(edge);
                self.message = match bank.edge {
                    Some(true) => "Turn jog to adjust Loop In.",
                    Some(false) => "Turn jog to adjust Loop Out.",
                    None => "Loop edit off.",
                }
                .into();
            }
            0 => {
                bank.last = None;
                self.edit_loop(d, Deck::loop_in);
            }
            1 => self.edit_loop(d, Deck::loop_out),
            2 if active.is_some() => self.edit_loop(d, Deck::toggle_loop),
            2 | 3 => {
                let [a, b] = bank.last.ok_or("Set a loop first.")?;
                self.edit_loop(d, |deck| deck.recall_loop(a, b));
            }
            4 | 5 => {
                bank.slot = if pad == 4 {
                    bank.slot.saturating_sub(1)
                } else {
                    (bank.slot + 1).min(7)
                };
                let slot = bank.slot;
                let row = self.timing_row(d).ok_or("Load a track first.")?;
                let saved = self.library.rows[row].loops[slot];
                if let Some([a, b]) = saved {
                    self.midi.pads[d].last = saved;
                    if active.is_some() {
                        self.edit_loop(d, |deck| deck.recall_loop(a, b));
                        if !self.message.is_empty() {
                            return Ok(());
                        }
                    }
                }
                self.message = format!(
                    "Loop slot {} · {}",
                    slot + 1,
                    if saved.is_some() { "saved" } else { "empty" }
                );
            }
            6 => {
                let slot = bank.slot;
                let span = bank.last.ok_or("Set a loop before saving it.")?;
                let row = self.timing_row(d).ok_or("Load a track first.")?;
                self.library.edit_row(row).loops[slot] = Some(span);
                self.mark_settings_dirty();
                self.message = format!("Loop saved to slot {}", slot + 1);
            }
            _ => return Err("Unknown manual loop action.".into()),
        }
        Ok(())
    }

    pub(super) fn turn_loop_edge(&mut self, d: usize, delta: i32) -> bool {
        let Some(edge) = self.midi.pads[d].edge else {
            return false;
        };
        if self.current_span(d) != self.midi.pads[d].last {
            self.midi.pads[d].edge = None;
            return true;
        }
        self.edit_loop(d, |deck| deck.adjust_loop(edge, f64::from(delta) * 0.001));
        self.midi.pads[d].last = self.current_span(d);
        true
    }
}
