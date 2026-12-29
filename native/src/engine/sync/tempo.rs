use super::Engine;

pub(crate) const MIN_RATE: f64 = 0.25;
pub(crate) const MAX_RATE: f64 = 4.;
pub(crate) const RANGE_ERROR: &str = "Matched tempo exceeds a deck's 0.25×–4× transport range.";

// Allow roundoff when differencing fractional source frames across a block.
pub(crate) fn bounded_rate(rate: f64) -> Option<f64> {
    (MIN_RATE - 1e-6..=MAX_RATE + 1e-6)
        .contains(&rate)
        .then(|| rate.clamp(MIN_RATE, MAX_RATE))
}

impl Engine {
    // A seek, Cue return or rewind can cross tempo markers with no live
    // master. Restore the group BPM before electing the next leader.
    pub(super) fn retime_armed_group(&mut self) {
        let Some(bpm) = self.linked_bpm.take() else {
            return;
        };
        for deck in self.decks.iter_mut().filter(|d| d.synced) {
            let Some(grid) = &deck.grid else { continue };
            if let Some(rate) = bounded_rate(bpm / grid.local_bpm(deck.position)) {
                deck.rate = rate;
                self.linked_bpm = Some(bpm);
            } else {
                deck.leave();
                deck.sync_loss = Some(RANGE_ERROR);
            }
        }
    }

    // An explicit fader gesture retimes the linked group. Sync engagement
    // still changes only the incoming deck. Validate all rates before writing.
    pub fn set_rate(&mut self, d: usize, rate: f64) -> Result<(), &'static str> {
        let Some(deck) = self.decks.get(d).filter(|_| rate.is_finite()) else {
            return Err("Choose a valid deck and tempo.");
        };
        let rate = rate.clamp(MIN_RATE, MAX_RATE);
        if !deck.synced && self.master_deck != Some(d) {
            let deck = &mut self.decks[d];
            deck.leave();
            deck.rate = rate;
            return Ok(());
        }
        let source_bpm = |i: usize| {
            let deck = &self.decks[i];
            deck.grid
                .as_ref()
                .map(|g| g.local_bpm(deck.position))
                .filter(|bpm| bpm.is_finite() && *bpm > 0.)
                .ok_or("Set a valid BPM before changing linked tempo.")
        };
        let bpm = source_bpm(d)? * rate;
        let mut rates = [None; 4];
        for (i, member) in self.decks.iter().enumerate() {
            if member.synced || self.master_deck == Some(i) {
                rates[i] = Some(bounded_rate(bpm / source_bpm(i)?).ok_or(RANGE_ERROR)?);
            }
        }
        self.linked_bpm = Some(bpm);
        for (deck, rate) in self.decks.iter_mut().zip(rates) {
            if let Some(rate) = rate {
                deck.rate = rate;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::track;

    #[test]
    fn follower_gesture_moves_group_or_none_and_keeps_unlinked_deck_independent() {
        let mut e = Engine::default();
        for (deck, bpm) in e.decks.iter_mut().zip([120., 80., 32., 90.]) {
            deck.load(track(8000, bpm, |_| [0.1; 2]));
        }
        e.decks[0].toggle();
        e.sync(1).unwrap();
        e.sync(2).unwrap();
        e.decks[1].toggle();
        e.render(&mut [[0.; 2]; 500], 8000);
        assert_eq!(e.decks[0].rate, 1.);
        assert!((e.decks[1].position - 750.).abs() < 1e-5);
        let rates = |e: &Engine| e.decks.each_ref().map(|d| d.rate);
        let before = rates(&e);
        assert_eq!(e.set_rate(1, 1.75), Err(RANGE_ERROR));
        assert_eq!(rates(&e), before);
        e.set_rate(1, 1.2).unwrap();
        assert_eq!(rates(&e), [0.8, 1.2, 3., 1.]);
        assert!(e.decks[2].synced && !e.decks[2].playing);
        e.render(&mut [[0.; 2]; 500], 8000);
        assert!(e.decks[1].synced && (e.decks[1].position - 1350.).abs() < 1e-5);
    }
}
