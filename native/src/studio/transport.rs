use super::{Deck, Studio};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CueSource {
    Pointer,
    Keyboard,
    FocusedButton,
    Midi,
}

impl Studio {
    pub fn act(&mut self, d: usize, action: fn(&mut Deck)) {
        // A newer on-screen Stop or Play retires older queued MIDI commands.
        self.midi.invalidate(d);
        self.act_from(d, action, CueSource::Pointer);
    }

    pub fn press_cue_button(&mut self, d: usize) {
        self.midi.invalidate(d);
        self.act_from(d, Deck::cue_down, CueSource::FocusedButton);
    }

    pub fn release_cue_button(&mut self, d: usize) {
        self.release_from(CueSource::FocusedButton, Some(d));
    }

    pub fn press_cue_key(&mut self, d: usize) {
        self.midi.invalidate(d);
        self.act_from(d, Deck::cue_down, CueSource::Keyboard);
    }

    pub(super) fn act_from(&mut self, d: usize, action: fn(&mut Deck), source: CueSource) {
        self.cancel_autoplay(d);
        self.midi.retire_jog(d);
        self.scratch.forget(d);
        self.pending[d] = None;
        self.cue_source[d] = source;
        self.held[d] = self.edit_transport(|e| {
            e.decks[d].end_scratch();
            action(&mut e.decks[d]);
            // Play latches the pad. Cue ignores an audition, so return it here
            // when the local action has retired the controller release.
            if source != CueSource::Midi && e.decks[d].pitch_audition() {
                e.decks[d].release_pitch();
            }
            e.transport_changed();
            e.decks[d].auditioning()
        });
    }

    pub fn stop_all(&mut self) {
        for d in 0..4 {
            self.midi.invalidate(d);
        }
        self.scratch = Default::default();
        self.pending.fill(None);
        self.reset_drops();
        self.cancel_advances();
        self.finish_cues(false);
        self.audio.edit(|e| {
            e.decks.iter_mut().for_each(Deck::pause);
            e.transport_changed();
        });
    }

    pub fn finish_cues(&mut self, latch: bool) {
        self.finish_owned(self.held, latch);
    }

    pub fn finish_pointer_cue(&mut self, latch: bool) {
        self.finish_owned(
            std::array::from_fn(|i| self.held[i] && self.cue_source[i] == CueSource::Pointer),
            latch,
        );
    }

    pub fn release_cue_key(&mut self, d: usize) {
        self.release_from(CueSource::Keyboard, Some(d));
    }

    pub(super) fn release_from(&mut self, source: CueSource, deck: Option<usize>) {
        self.finish_owned(
            std::array::from_fn(|i| {
                self.held[i] && self.cue_source[i] == source && deck.is_none_or(|d| d == i)
            }),
            false,
        );
    }

    fn finish_owned(&mut self, owners: [bool; 4], latch: bool) {
        if !owners.contains(&true) {
            return;
        }
        for (i, owned) in owners.into_iter().enumerate() {
            if owned {
                self.held[i] = false;
            }
        }
        self.edit_transport(|e| {
            for (deck, owner) in e.decks.iter_mut().zip(owners) {
                if owner && deck.auditioning() {
                    if latch { deck.toggle() } else { deck.cue_up() }
                }
            }
            e.transport_changed();
        });
    }
}
