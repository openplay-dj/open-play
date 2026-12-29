mod fader;
mod input;
mod jog;
mod mixer;
mod pads;
mod presence;
mod preset;
mod transport;

use super::Studio;
use eframe::egui::Context;
use fader::Fader;
use input::Input;
pub use input::sources;
use preset::Action;
pub use preset::{BackwardNote, BrowseAction, Mapping};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Midi {
    input: Option<Input>,
    faders: [Fader; 4],
    jogs: [jog::Jog; 4],
    mixer: mixer::Mixer,
    pads: [pads::Bank; 4],
    pub full_loop_pads: bool,
    browse: VecDeque<BrowseAction>,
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
        backward: Option<BackwardNote>,
        ctx: Context,
    ) -> Result<(), String> {
        let source = presence::Presence::new(id)?;
        let input = Input::connect(id, name, mapping, backward, ctx)?;
        self.select(Some(input));
        self.watch = Some((source, Instant::now()));
        Ok(())
    }

    pub(crate) fn take_browse(&mut self) -> Option<BrowseAction> {
        self.browse.pop_front()
    }

    pub(super) fn mixer_settings(&mut self, settings: crate::engine::MixerSettings) {
        self.mixer
            .reset_disabled(settings.filters, settings.disabled);
    }

    pub fn relative(&self, deck: usize) -> bool {
        self.faders[deck].relative
    }

    pub(super) fn invalidate(&mut self, deck: usize) {
        self.retire_jog(deck);
        self.pads[deck].release_controls();
        if let Some(input) = &mut self.input {
            input.since[deck] = Instant::now();
        }
    }

    pub(super) fn reset(&mut self, deck: usize) {
        self.invalidate(deck);
        self.faders[deck] = Fader::default();
        self.mixer.reset_deck(deck);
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
        let mut loading = self.pending.map(|job| job.is_some());
        for command in &self.midi.browse {
            if let BrowseAction::Load(index) = *command {
                loading[index] = true;
            }
        }
        let (leader, follower) = self.audio.edit(|e| {
            let (leader, follower) = e.sync_pair(d, self.count)?;
            if loading[leader] || loading[follower] {
                return Err("Wait for the track to load before syncing.".to_owned());
            }
            e.sync(follower)?;
            Ok((leader, follower))
        })?;
        self.midi.faders[leader].relative = false;
        self.midi.faders[follower].relative = false;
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
        self.drop_wheels();
        self.drop_pads();
        self.midi.select(None);
        self.release_from(super::CueSource::Midi, None);
    }

    pub(crate) fn check_midi(&mut self, ctx: &Context) {
        self.expire_wheels(ctx);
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
        // A hidden library must never replay browse/load on a later frame.
        self.midi.browse.clear();
        let mut loading = [false; 4];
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
            if let Action::Pad { note, down: false } = action {
                self.release_midi_pad(d, note);
                continue;
            }
            if matches!(action, Action::Cue(false)) {
                self.release_from(super::CueSource::Midi, Some(d));
                continue;
            }
            if let Action::Touch { down: false, fast } = action {
                self.release_wheel(d, fast);
                continue;
            }
            if self.staged_backup.is_some() {
                if matches!(action, Action::Touch { .. }) {
                    input.retire_touch(d);
                }
                continue;
            }
            if let Action::Browse(command) = action {
                if let BrowseAction::Load(dest) = command {
                    if self.pending[dest].is_some() || loading[dest] {
                        continue;
                    }
                    // Library selection is resolved later in this frame. Don't
                    // let a follow-up Play start the track being replaced.
                    loading[dest] = true;
                }
                self.midi.browse.push_back(command);
                continue;
            }
            if !matches!(action, Action::Crossfade(_) | Action::Channel(..))
                && (d >= self.count
                    || loading[d]
                    || self.pending[d].is_some()
                    || (self.loaded[d].is_none()
                        && !matches!(
                            action,
                            Action::Pad {
                                note: 0x70..=0x7f,
                                ..
                            }
                        )))
            {
                if matches!(action, Action::Touch { .. }) {
                    input.retire_touch(d);
                }
                continue;
            }
            let label = if matches!(action, Action::Crossfade(_)) {
                "Mixer"
            } else {
                ["A", "B", "C", "D"][d]
            };
            let result = self.controller_action(d, action);
            if let Err(reason) = result {
                self.message = format!("MIDI {label} · {reason}");
            } else if self.message.starts_with("MIDI ") {
                self.message.clear();
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn simulated(mapping: Mapping) -> (Input, impl FnMut(&[u8]) -> bool) {
    simulated_with_backward(mapping, None)
}

#[cfg(test)]
pub(crate) fn simulated_with_backward(
    mapping: Mapping,
    backward: Option<BackwardNote>,
) -> (Input, impl FnMut(&[u8]) -> bool) {
    let (device, mut sender) = Input::channel("Test input".into(), mapping, backward);
    (device, move |bytes| sender.send(bytes))
}
