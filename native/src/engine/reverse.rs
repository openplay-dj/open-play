use super::{Deck, Engine, Fade, LoopRegion};

#[cfg(test)]
mod tests;

impl Engine {
    pub fn toggle_reverse(&mut self, d: usize) -> Result<(), &'static str> {
        let deck = self.decks.get_mut(d).ok_or("Choose a visible deck.")?;
        if deck.frames() == 0. {
            return Err("Load a track first.");
        }
        if deck.scratching() {
            return Err("Release scratch first.");
        }
        if deck.audition || deck.rolling() {
            return Err("Release Cue or Roll first.");
        }
        if deck.censoring() {
            return Err("Release Censor first.");
        }
        if deck.slip && deck.playing && !deck.reverse {
            return deck.slip_toggle();
        }
        if deck.fade.is_some() {
            return Err("Wait for the current transition to finish.");
        }
        // Keep the same PCM and source clock. Finish validation before releasing
        // the beat clock so a refused gesture cannot change anybody's tempo.
        if deck.playing {
            deck.fade = Some(Fade::leaving(deck));
        }
        deck.natural_end = false;
        deck.reverse = !deck.reverse;
        self.unsync(d);
        Ok(())
    }
}

impl Deck {
    pub(super) fn rewind_for_play(&mut self) {
        if self.reverse {
            if self.position <= 0. && self.region.is_none() {
                self.position = self.frames();
            }
        } else if self.position >= self.frames() {
            // An armed deck may restart first and become master. Carry the
            // linked BPM across the rewind, not the tail segment's speed.
            if self.synced
                && let Some(grid) = &self.grid
            {
                let bpm = self.rate * grid.local_bpm(self.position);
                if let Some(rate) = super::sync::bounded_rate(bpm / grid.local_bpm(0.)) {
                    self.rate = rate;
                } else {
                    self.leave();
                    self.sync_loss = Some(super::sync::RANGE_ERROR);
                }
            }
            self.position = 0.;
        }
    }
}

impl LoopRegion {
    pub(super) fn wrap_back(self, frame: f64) -> f64 {
        if frame <= self.start {
            self.end - (self.start - frame).rem_euclid(self.end - self.start)
        } else {
            frame
        }
    }
}

// Position is a source boundary. The last frame in [0, end) is end - 1.
pub(super) fn available(reverse: bool, pos: f64, len: f64) -> bool {
    if reverse {
        pos > 0. && pos <= len
    } else {
        (0.0..len).contains(&pos)
    }
}
