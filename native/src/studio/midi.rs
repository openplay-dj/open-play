mod fader;
mod input;

use super::Studio;
use fader::Fader;
use input::Action;
pub use input::{Input, Mapping, sources};
use std::time::Instant;

#[derive(Default)]
pub struct Midi {
    input: Option<Input>,
    faders: [Fader; 4],
}

impl Midi {
    pub fn active(&self) -> Option<&Input> {
        self.input.as_ref()
    }

    pub fn select(&mut self, input: Option<Input>) {
        *self = Self {
            input,
            ..Default::default()
        };
    }

    pub fn relative(&self, deck: usize) -> bool {
        self.faders[deck].relative
    }

    pub(super) fn invalidate(&mut self, deck: usize) {
        if let Some(input) = &mut self.input {
            input.since[deck] = Instant::now();
        }
    }

    pub(super) fn reset(&mut self, deck: usize) {
        self.invalidate(deck);
        self.faders[deck] = Fader::default();
    }

    pub(super) fn reload_rate(&self, deck: usize, range: f64) -> Option<f64> {
        if self.relative(deck) {
            self.faders[deck].physical(range)
        } else {
            None
        }
    }
}

impl Studio {
    pub fn choose_master(&mut self, d: usize) -> Result<(), String> {
        self.audio.edit(|e| e.select_master(d))?;
        self.midi.faders[d].relative = false;
        Ok(())
    }

    pub fn sync_deck(&mut self, d: usize) -> Result<(), String> {
        self.audio.edit(|e| e.sync(d))?;
        self.midi.faders[d].relative = false;
        Ok(())
    }

    pub fn release_sync(&mut self, d: usize) -> Result<(), String> {
        let mapped = self.midi.active().is_some_and(|i| d < i.mapping.decks());
        let fader = &mut self.midi.faders[d];
        let range = self.pitch[d].hardware_span();
        self.audio.edit(|e| {
            if e.decks[d].synced || e.master_deck == Some(d) {
                e.unsync(d);
                fader.relative = mapped;
            } else if mapped && fader.relative {
                fader.restore(e, d, range)?;
            }
            Ok(())
        })
    }

    pub(crate) fn poll_midi(&mut self) {
        for _ in 0..input::CAPACITY {
            let Some(input) = self.midi.input.as_mut() else {
                return;
            };
            let (d, action) = match input.next() {
                Ok(Some(pair)) => pair,
                Ok(None) => return,
                Err(err) => {
                    self.midi.select(None);
                    self.message = err.into();
                    return;
                }
            };
            if d >= self.count || self.pending[d].is_some() || self.loaded[d].is_none() {
                continue;
            }
            let result = match action {
                Action::Off => self.release_sync(d),
                Action::Sync => self.sync_deck(d),
                Action::Position(value, ignore) => {
                    let fader = &mut self.midi.faders[d];
                    let range = self.pitch[d].hardware_span();
                    self.audio
                        .edit(|e| fader.motion(e, d, range, value, ignore))
                        .map_err(String::from)
                }
            };
            if let Err(reason) = result {
                self.message = format!("MIDI {} · {reason}", (b'A' + d as u8) as char);
            } else if self.message.starts_with("MIDI ") {
                self.message.clear();
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn simulated(mapping: Mapping) -> (Input, impl FnMut(&[u8]) -> bool) {
    let (device, mut sender) = Input::channel("Test input".into(), mapping);
    (device, move |bytes| sender.send(bytes))
}
