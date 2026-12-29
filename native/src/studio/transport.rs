use super::{Deck, Studio};

impl Studio {
    pub fn act(&mut self, d: usize, action: fn(&mut Deck)) {
        self.cancel_autoplay(d);
        self.scratch.forget(d);
        self.pending[d] = None;
        self.cue_keys[d] = false;
        self.held[d] = self.edit_transport(|e| {
            e.decks[d].end_scratch();
            action(&mut e.decks[d]);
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
            std::array::from_fn(|i| self.held[i] && !self.cue_keys[i]),
            latch,
        );
    }

    pub fn release_cue_key(&mut self, d: usize) {
        if self.cue_keys[d] && self.held[d] {
            self.finish_owned(std::array::from_fn(|i| i == d), false);
        }
    }

    fn finish_owned(&mut self, owners: [bool; 4], latch: bool) {
        if !owners.contains(&true) {
            return;
        }
        for (i, owned) in owners.into_iter().enumerate() {
            if owned {
                self.cue_keys[i] = false;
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
