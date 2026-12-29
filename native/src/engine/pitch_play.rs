// A paused pad borrows the audition guards, never the ordinary Cue position.
// Playing decks either jump like a Hot Cue or keep their clock under Slip.
use super::{Deck, Engine, Fade};

impl Engine {
    pub fn pitch_pad(&mut self, d: usize, seconds: f64, shift: i8) -> Result<(), &'static str> {
        self.trigger_pad(d, seconds, Some(shift))
    }

    // Ordinary Hot Cues share the hold and Slip transport, without forcing
    // Key Lock or changing the current pitch and Key Sync relationship.
    pub fn trigger_pad(
        &mut self,
        d: usize,
        seconds: f64,
        shift: Option<i8>,
    ) -> Result<(), &'static str> {
        let deck = self.decks.get_mut(d).ok_or("Choose a deck.")?;
        let track = deck.track.as_ref().ok_or("Load a track first.")?;
        let target = seconds * f64::from(track.rate);
        if track.rate == 0
            || !(0.0..deck.frames()).contains(&target)
            || (deck.reverse && target == 0.)
        {
            return Err("Choose a playable cue for this direction.");
        }
        if deck.scratching() {
            return Err("Release scratch first.");
        }
        if deck.auditioning() || deck.rolling() || deck.censoring() || deck.slip_reverse() {
            return Err("Release Cue, Roll, Censor or Slip Reverse first.");
        }
        if shift.is_some_and(|s| !(-24..=24).contains(&s)) {
            return Err("Choose a valid pitch offset.");
        }
        deck.natural_end = false;
        let temporary = !deck.playing || deck.pitch_return.is_some();
        let slip = deck.slip && !temporary;
        if slip {
            deck.overlay.start_pitch(target, deck.reverse);
        } else {
            if deck.playing && deck.position != target {
                deck.fade = Some(Fade::leaving(deck));
            }
            deck.reader = Default::default();
            deck.region = None;
            deck.pending_in = None;
            deck.leave();
            deck.position = target;
            deck.stopped = false;
            deck.begin_playback();
        }
        if let Some(shift) = shift {
            deck.apply_pitch(true, shift);
        }
        deck.pitch_return = temporary.then_some(target);
        deck.audition = temporary;
        if !slip && self.master_deck == Some(d) {
            self.unsync(d);
        }
        self.transport_changed();
        Ok(())
    }
}

impl Deck {
    pub fn pitch_audition(&self) -> bool {
        self.pitch_return.is_some()
    }
    pub fn release_pitch(&mut self) {
        self.overlay.end_pitch();
        if let Some(at) = self.pitch_return {
            self.pause();
            self.position = at;
        }
    }
    pub fn checkpoint_position(&self) -> f64 {
        // An audition returns to its mark, even if the app closes mid-hold.
        if self.auditioning() {
            self.cue
        } else {
            self.pitch_return.unwrap_or(self.position)
        }
    }
}

#[cfg(test)]
mod tests;
