use super::{Action, Studio};
use crate::{engine::Deck, studio::CueSource};

impl Studio {
    pub(super) fn controller_action(&mut self, d: usize, action: Action) -> Result<(), String> {
        match action {
            Action::Browse(_) => unreachable!("queued before deck dispatch"),
            Action::Crossfade(raw) => self.audio.edit(|e| self.midi.mixer.crossfade(e, raw))?,
            Action::Channel(cc, raw) => self
                .audio
                .edit(|e| self.midi.mixer.channel(e, d, cc, raw))?,
            Action::Jog { delta, .. } if self.turn_loop_edge(d, delta) => (),
            Action::Touch { .. } if self.midi.editing_loop(d) => (),
            Action::Jog { surface, delta, at } => self.jog_motion(d, surface, delta, at)?,
            Action::Touch { fast, .. } => self.press_wheel(d, fast)?,
            Action::Vinyl => self.toggle_vinyl(d),
            Action::Pad { note, .. } => self.press_midi_pad(d, note)?,
            Action::Play => self.act_from(d, Deck::toggle, CueSource::Midi),
            Action::Cue(true) if !self.held[d] => self.act_from(d, Deck::cue_down, CueSource::Midi),
            Action::Cue(_) => (),
            Action::HeadphoneCue => self.audio.edit(|e| {
                let deck = &mut e.decks[d];
                deck.headphone = !deck.headphone;
            }),
            Action::Quantize => self.audio.edit(|e| {
                let deck = &mut e.decks[d];
                deck.quantize = !deck.quantize;
            }),
            Action::Slip if self.held[d] => return Err("Release Cue before changing Slip.".into()),
            Action::Slip => self.audio.edit(|e| {
                let deck = &mut e.decks[d];
                deck.set_slip(!deck.slip);
            }),
            Action::Range => self.pitch[d].cycle(),
            Action::Previous => self.previous(d),
            Action::TapTempo(at) => {
                if let Some(bpm) = self.tap_bpm(d, at)
                    && let Some((deck, value)) = &mut self.editor
                    && *deck == d
                {
                    *value = bpm;
                }
            }
            Action::LoopIn => self.edit_loop(d, Deck::loop_in),
            Action::LoopOut => self.edit_loop(d, Deck::loop_out),
            Action::AutoLoopFour => self.edit_loop(d, |deck| deck.auto_pad(4.)),
            Action::LoopHalf | Action::LoopDouble => self.edit_loop(d, |deck| {
                deck.resize_loop(matches!(action, Action::LoopDouble))
            }),
            Action::Stutter => {
                self.cancel_autoplay(d);
                self.edit_transport(|e| {
                    let deck = &e.decks[d];
                    if deck.reverse {
                        return Err("Release Reverse before stutter.");
                    }
                    e.seek_preview(d, deck.cue_fraction())?;
                    if !e.decks[d].playing {
                        e.decks[d].toggle();
                        e.transport_changed();
                    }
                    Ok::<(), &'static str>(())
                })?;
            }
            Action::Off => self.release_sync(d)?,
            Action::Sync => self.sync_deck(d)?,
            Action::Position(value, ignore) => {
                let fader = &mut self.midi.faders[d];
                let range = self.pitch[d].hardware_span();
                self.audio
                    .edit(|e| fader.motion(e, d, range, value, ignore))?;
            }
        }
        Ok(())
    }
}
