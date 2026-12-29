use super::{Deck, Engine, Fade};

const LIMITS: std::ops::RangeInclusive<f64> = 0.84..=1.16;

#[derive(Clone, Copy)]
struct Reference {
    beat: f64,
    bpm: f64,
}

impl Deck {
    fn reference(&self) -> Option<Reference> {
        let grid = self.grid.as_ref()?;
        if !self.playing || self.audition || !(0.0..self.frames()).contains(&self.position) {
            return None;
        }
        let beat = grid.beat_at(self.position);
        let bpm = grid.local_bpm(self.position) * self.rate;
        (beat.is_finite() && bpm.is_finite() && bpm > 0.).then_some(Reference { beat, bpm })
    }

    fn leave(&mut self) {
        self.synced = false;
        self.armed = false;
    }

    // Validate both the destination and its local tempo before touching the transport.
    fn follow(&mut self, master: Reference, align: bool) -> Result<(), &'static str> {
        let grid = self
            .grid
            .as_ref()
            .ok_or("Set a beatgrid on this deck first.")?;
        if self.frames() == 0. {
            return Err("Load a track first.");
        }
        let mut target = self.position;
        if align && self.playing && !self.audition {
            let beat = grid.beat_at(target);
            let nearest = master.beat + (beat - master.beat).round();
            target = self
                .region
                .map_or_else(|| grid.frame_at(nearest), |r| r.align(grid, nearest));
            if target < 0. {
                target = grid.frame_at(nearest + 1.);
            } else if target >= self.frames() {
                target = grid.frame_at(nearest - 1.);
            }
            if !(0.0..self.frames()).contains(&target) {
                return Err("No matching beat in this track.");
            }
        }
        let rate = master.bpm / grid.local_bpm(target);
        if !LIMITS.contains(&rate) {
            return Err("Sync exceeds the ±16% tempo range.");
        }
        if (target - self.position).abs() > 1e-5 {
            if !self.armed {
                if self.fade.is_some() {
                    return Err("Sync is already aligning this deck.");
                }
                self.fade = Some(Fade::new(self.position, self.rate * (1. + self.bend)));
            }
            self.position = target;
        }
        self.rate = rate;
        self.synced = true;
        self.armed = !self.playing || self.audition;
        Ok(())
    }
}

impl Engine {
    fn reference(&self, d: usize) -> Option<Reference> {
        self.decks.get(d)?.reference()
    }

    pub fn sync(&mut self, d: usize) -> Result<(), String> {
        if d >= self.decks.len() || self.decks[d].audition {
            return Err("Choose a deck outside cue preview.".into());
        }
        if self.master_deck == Some(d) && self.reference(d).is_some() {
            return Err("Press Sync on the incoming deck.".into());
        }
        let (index, master) = self
            .master_deck
            .into_iter()
            .chain(0..self.decks.len())
            .filter(|&i| i != d)
            .find_map(|i| self.reference(i).map(|clock| (i, clock)))
            .ok_or("Play another deck with a beatgrid first.")?;
        self.decks[d].follow(master, true)?;
        self.master_deck = Some(index);
        self.decks[index].leave();
        Ok(())
    }

    pub fn select_master(&mut self, d: usize) -> Result<(), String> {
        self.reference(d)
            .ok_or("Play a track with a beatgrid first.")?;
        if self.master_deck == Some(d) {
            return Ok(());
        }
        if !self.decks[d].synced {
            // A new, unrelated group must not drag the old group to its tempo.
            self.decks.iter_mut().for_each(Deck::leave);
        }
        self.decks[d].leave();
        self.master_deck = Some(d);
        self.transport_changed();
        Ok(())
    }

    pub fn unsync(&mut self, d: usize) {
        if let Some(deck) = self.decks.get_mut(d) {
            deck.leave();
        }
        if self.master_deck == Some(d) {
            self.master_deck = None;
            self.transport_changed();
        }
    }

    pub fn set_rate(&mut self, d: usize, rate: f64) {
        if let Some(deck) = self.decks.get_mut(d).filter(|_| rate.is_finite()) {
            deck.leave();
            deck.rate = rate.clamp(*LIMITS.start(), *LIMITS.end());
            self.transport_changed();
        }
    }

    pub fn grid_changed(&mut self, d: usize) {
        self.decks.iter_mut().for_each(Deck::refresh_loop);
        let master_changed = self.master_deck == Some(d);
        self.refresh(|i| master_changed || i == d);
    }

    pub fn transport_changed(&mut self) {
        self.refresh(|_| false);
    }

    fn refresh(&mut self, realign: impl Fn(usize) -> bool) {
        if let Some(old) = self.master_deck.filter(|&i| self.reference(i).is_none()) {
            // Pause keeps the group intact, even when every deck is silent.
            // Stop, load and invalidated grids retire the previous reference.
            let linked = self.decks.iter().any(|deck| deck.synced);
            let deck = &mut self.decks[old];
            if linked && !deck.stopped && deck.grid.is_some() {
                deck.synced = true;
                deck.armed = true;
            }
            self.master_deck = None;
        }
        if self.master_deck.is_none() {
            let Some(i) = self
                .decks
                .iter()
                .position(|deck| deck.synced && deck.reference().is_some())
            else {
                return;
            };
            self.decks[i].leave();
            self.master_deck = Some(i);
        }
        let Some(master) = self.master_deck.and_then(|i| self.reference(i)) else {
            return;
        };
        for (i, deck) in self.decks.iter_mut().enumerate() {
            if deck.synced && deck.follow(master, deck.armed || realign(i)).is_err() {
                deck.leave();
            }
        }
    }
}
