use super::{Action, Studio};
use crate::{engine::Deck, studio::CueSource};

fn auto_four(deck: &mut Deck) -> Result<(), String> {
    if deck.loop_range().is_some() {
        return if !deck.manual_loop() && deck.loop_beats == 4 {
            deck.toggle_loop()
        } else {
            deck.set_loop_beats(4)
        };
    }
    let previous = deck.loop_beats;
    deck.set_loop_beats(4)?;
    deck.toggle_loop()
        .inspect_err(|_| deck.loop_beats = previous)
}

impl Studio {
    pub(super) fn controller_action(&mut self, d: usize, action: Action) -> Result<(), String> {
        match action {
            Action::Browse(_) => unreachable!("queued before deck dispatch"),
            Action::Crossfade(raw) => self.audio.edit(|e| self.midi.mixer.crossfade(e, raw))?,
            Action::Channel(cc, raw) => self
                .audio
                .edit(|e| self.midi.mixer.channel(e, d, cc, raw))?,
            Action::Jog { surface, delta, at } => self.jog_motion(d, surface, delta, at)?,
            Action::Touch { fast, .. } => self.press_wheel(d, fast)?,
            Action::Vinyl => self.toggle_vinyl(d),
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
            Action::AutoLoopFour => self.edit_loop(d, auto_four),
            Action::LoopHalf | Action::LoopDouble => self.edit_loop(d, |deck| {
                if deck.manual_loop() {
                    return Err("Exit the manual loop before changing beat size.".into());
                }
                let beats = if matches!(action, Action::LoopHalf) {
                    (deck.loop_beats / 2).max(1)
                } else {
                    (deck.loop_beats * 2).min(32)
                };
                deck.set_loop_beats(beats)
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
