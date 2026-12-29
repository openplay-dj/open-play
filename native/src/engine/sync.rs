use super::{Arc, Deck, Engine, Fade, Grid, Track};

mod alignment;
mod grid_edit;
mod order;
use alignment::Alignment;
mod tempo;
pub(super) use tempo::{RANGE_ERROR, bounded_rate};

#[derive(Clone, Copy)]
struct Reference {
    alignment: Alignment,
    beat: f64,
    bpm: f64,
}

impl Deck {
    fn reference(&self, bar_sync: bool) -> Option<Reference> {
        let grid = self.grid.as_ref()?;
        if self.reverse
            || self.scratch.manual()
            || !self.playing
            || self.audition
            || self.manual_loop()
            || !(0.0..self.frames()).contains(&self.position)
        {
            return None;
        }
        let beat = grid.beat_at(self.position);
        let bpm = grid.local_bpm(self.position) * self.rate;
        (beat.is_finite() && bpm.is_finite() && bpm > 0.).then_some(Reference {
            beat,
            bpm,
            alignment: Alignment::for_master(self, bar_sync),
        })
    }

    pub(crate) fn replace_paused(
        &mut self,
        track: Arc<Track>,
        grid: Option<Arc<Grid>>,
        maintain_sync: bool,
    ) -> Option<Arc<Track>> {
        // Read membership at installation. The DJ may have released Sync
        // while decoding. The normal transport refresh owns the current BPM.
        let rearm = maintain_sync && self.synced;
        let old = self.track.take();
        self.load(track);
        self.grid = grid;
        if rearm {
            if self.grid.is_some() {
                self.synced = true;
                self.armed = true;
            } else {
                self.sync_loss = Some("Sync released because the new track has no beat grid.");
            }
        }
        old
    }

    pub(super) fn leave(&mut self) {
        self.sync_loss = None;
        self.synced = false;
        self.armed = false;
    }

    // Validate both the destination and its local tempo before touching the transport.
    fn follow(&mut self, master: Reference, align: bool) -> Result<(), &'static str> {
        if align && self.playing && self.scratch.manual() {
            return Err("Release the scratch gesture before aligning.");
        }
        if self.reverse {
            return Err("Turn Reverse off before syncing.");
        }
        if self.manual_loop() {
            return Err("Exit the manual loop before syncing.");
        }
        let grid = self
            .grid
            .as_ref()
            .ok_or("Set a beatgrid on this deck first.")?;
        if self.frames() == 0. {
            return Err("Load a track first.");
        }
        let mut target = self.position;
        if align && self.playing && !self.audition {
            target = match master.alignment {
                Alignment::Beat => self.beat_target(grid, master.beat)?,
                Alignment::Bar if self.bar_compatible() => self.bar_target(grid, master.beat)?,
                Alignment::Bar | Alignment::Tempo => self.position,
            };
        }
        let rate = bounded_rate(master.bpm / grid.local_bpm(target)).ok_or(RANGE_ERROR)?;
        if (target - self.position).abs() > 1e-5 {
            if !self.armed {
                if self.fade.is_some() {
                    return Err("Sync is already aligning this deck.");
                }
                self.fade = Some(Fade::leaving(self));
            }
            self.end_roll();
            self.position = target;
        }
        self.rate = rate;
        self.sync_loss = None;
        self.synced = true;
        self.armed = !self.playing || self.audition;
        Ok(())
    }
}

impl Engine {
    fn reference(&self, d: usize) -> Option<Reference> {
        self.decks.get(d)?.reference(self.bar_sync)
    }

    pub fn sync(&mut self, d: usize) -> Result<(), String> {
        if d >= self.decks.len() || self.decks[d].audition {
            return Err("Choose a deck outside cue preview.".into());
        }
        if self.decks[d].scratch.manual() {
            return Err("Release the scratch gesture before aligning.".into());
        }
        if self.master_deck == Some(d) && self.reference(d).is_some() {
            return Err("Press Sync on the incoming deck.".into());
        }
        let (index, master) = self
            .sync_leader(Some(d))
            .ok_or("Play another deck with a beatgrid first.")?;
        self.decks[d].follow(master, true)?;
        // A new clock must not retime a previously paused group.
        if self.master_deck != Some(index) && !self.decks[index].synced {
            for (i, deck) in self.decks.iter_mut().enumerate() {
                if i != d && deck.synced {
                    deck.leave();
                }
            }
        }
        self.master_deck = Some(index);
        self.linked_bpm = Some(master.bpm);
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
        } else if let Some(previous) = self.master_deck
            && self.reference(previous).is_some()
        {
            // Moving Master within the group changes roles, not membership.
            self.decks[previous].synced = true;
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

    pub fn grids_changed(&mut self, affected: [bool; 4]) -> bool {
        // Compute all four windows before changing a loop or handing off Sync.
        let mut regions = [None; 4];
        for (i, (deck, changed)) in self.decks.iter().zip(affected).enumerate() {
            if changed {
                let Ok(region) = deck.loop_after_grid_edit(self.master_deck == Some(i)) else {
                    return false;
                };
                regions[i] = region;
            }
        }
        for (i, (deck, changed)) in self.decks.iter_mut().zip(affected).enumerate() {
            if !changed {
                continue;
            }
            deck.region = regions[i];
            // A shared edit can remove every grid, leaving no master to refresh followers.
            if deck.synced && deck.grid.is_none() {
                deck.leave();
                deck.sync_loss = Some("Sync released when the beat grid was removed.");
            }
        }
        let master_changed = self.master_deck.is_some_and(|m| affected[m]);
        self.refresh(|i| master_changed || affected[i]);
        true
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
            // A tempo marker may have fallen inside the master's final block.
            // Transfer its last playable tempo, not the one at the block start.
            if deck.natural_end
                && let Some(grid) = &deck.grid
            {
                self.linked_bpm = Some(grid.local_bpm(deck.position.next_down()) * deck.rate);
            }
            if linked
                && !deck.reverse
                && !deck.stopped
                && deck.grid.is_some()
                && !deck.manual_loop()
            {
                deck.synced = true;
                deck.armed = true;
            }
            self.master_deck = None;
        }
        if self.master_deck.is_none() {
            self.retime_armed_group();
            let Some(i) = self
                .decks
                .iter()
                .enumerate()
                .filter(|(_, deck)| deck.synced && deck.reference(self.bar_sync).is_some())
                .min_by_key(|(_, deck)| deck.started)
                .map(|(i, _)| i)
            else {
                return;
            };
            self.decks[i].leave();
            self.master_deck = Some(i);
        }
        let Some(master) = self.master_deck.and_then(|i| self.reference(i)) else {
            return;
        };
        self.linked_bpm = Some(master.bpm);
        for (i, deck) in self.decks.iter_mut().enumerate() {
            if deck.synced
                && let Err(reason) = deck.follow(master, deck.armed || realign(i))
            {
                deck.leave();
                deck.sync_loss = Some(reason);
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod relaunch;

#[cfg(test)]
mod boundaries;
