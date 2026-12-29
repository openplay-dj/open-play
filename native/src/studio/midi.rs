mod fader;
mod input;
mod presence;
mod transport;

use super::Studio;
use eframe::egui::Context;
use fader::Fader;
use input::{Action, Input};
pub use input::{Mapping, sources};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Midi {
    input: Option<Input>,
    faders: [Fader; 4],
    watch: Option<(presence::Presence, Instant)>,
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

    pub fn connect(
        &mut self,
        id: &str,
        name: &str,
        mapping: Mapping,
        ctx: Context,
    ) -> Result<(), String> {
        let source = presence::Presence::new(id)?;
        let input = Input::connect(id, name, mapping, ctx)?;
        self.select(Some(input));
        self.watch = Some((source, Instant::now()));
        Ok(())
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

    pub fn disconnect_midi(&mut self) {
        self.midi.select(None);
        self.release_from(super::CueSource::Midi, None);
    }

    pub(crate) fn check_midi(&mut self, ctx: &Context) {
        let Some((source, next)) = &mut self.midi.watch else {
            return;
        };
        let now = Instant::now();
        if now >= *next {
            if !source.connected() {
                self.disconnect_midi();
                self.message = "MIDI input lost. Reconnect in MIDI controls.".into();
                return;
            }
            *next = now + Duration::from_millis(200);
        }
        ctx.request_repaint_after(next.saturating_duration_since(now));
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
                    self.disconnect_midi();
                    self.message = err.into();
                    return;
                }
            };
            if matches!(action, Action::Cue(false)) {
                self.release_from(super::CueSource::Midi, Some(d));
                continue;
            }
            if self.staged_backup.is_some()
                || d >= self.count
                || self.pending[d].is_some()
                || self.loaded[d].is_none()
            {
                continue;
            }
            let result = self.controller_action(d, action);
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
