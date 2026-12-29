use super::{Deck, Engine, Fade};

mod tempo;
pub(super) use tempo::{RANGE_ERROR, bounded_rate};

#[derive(Clone, Copy)]
struct Reference {
    beat: f64,
    bpm: f64,
}

impl Deck {
    fn reference(&self) -> Option<Reference> {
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
        (beat.is_finite() && bpm.is_finite() && bpm > 0.).then_some(Reference { beat, bpm })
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
            let beat = grid.beat_at(target);
            let nearest = master.beat + (beat - master.beat).round();
            target = self
                .region
                .and_then(|r| r.align(grid, nearest))
                .unwrap_or_else(|| grid.frame_at(nearest));
            if target < 0. {
                target = grid.frame_at(nearest + 1.);
            } else if target >= self.frames() {
                target = grid.frame_at(nearest - 1.);
            }
            if !(0.0..self.frames()).contains(&target) {
                return Err("No matching beat in this track.");
            }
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
        self.decks.get(d)?.reference()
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
            .master_deck
            .into_iter()
            .chain(0..self.decks.len())
            .filter(|&i| i != d)
            .find_map(|i| self.reference(i).map(|clock| (i, clock)))
            .ok_or("Play another deck with a beatgrid first.")?;
        self.decks[d].follow(master, true)?;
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

    pub fn grid_changed(&mut self, d: usize) {
        for deck in &mut self.decks {
            deck.refresh_loop();
            // A shared edit can remove every grid, leaving no master to refresh followers.
            if deck.synced && deck.grid.is_none() {
                deck.leave();
                deck.sync_loss = Some("Sync released when the beat grid was removed.");
            }
        }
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
mod tests {
    use crate::engine::{Engine, tests::track};
    use std::sync::Arc;

    #[test]
    fn relaunch_warped_follower_first() {
        let mut e = Engine::default();
        for i in [0, 3] {
            e.decks[i].load(track(8000, 120., |_| [0.1; 2]));
        }
        let d = &mut e.decks[3];
        let tail = d.grid.as_ref().unwrap().warped([(16000., 150.)]).unwrap();
        d.grid = Some(Arc::new(tail));
        d.position = 23200.;
        e.decks[0].position = 1000.;
        e.decks[0].toggle();
        e.sync(3).unwrap();
        e.decks[3].toggle();
        e.render(&mut [[0.; 2]; 1001], 8000);
        assert!(e.decks[3].take_natural_end() && e.decks[3].synced);
        assert_eq!(e.decks[3].rate, 0.8);

        e.decks[0].pause();
        e.transport_changed();
        assert_eq!(e.master_deck, None);
        e.decks[3].toggle();
        e.render(&mut [[0.; 2]; 125], 8000);
        assert_eq!(e.master_deck, Some(3));
        assert_eq!(e.decks[3].rate, 1.);
        assert_eq!(e.decks[3].position, 125.);
        assert!(e.decks[0].synced && !e.decks[0].playing);
        e.decks[0].toggle();
        e.render(&mut [[0.; 2]; 64], 8000);
        assert_eq!(e.decks[0].rate, 1.);
        assert!((e.decks[0].position - e.decks[3].position).abs() < 1e-6);
    }

    #[test]
    fn tempo_marker_keeps_phase_or_reports_release() {
        for bpm in [125., 150., 300.] {
            let mut e = Engine::default();
            for d in &mut e.decks[..2] {
                d.load(track(8000, 120., |_| [0.1; 2]));
                d.toggle();
            }
            let b = &mut e.decks[1];
            b.grid = Some(Arc::new(
                b.grid
                    .as_ref()
                    .unwrap()
                    .warped([(if bpm == 300. { 2000. } else { 4000. }, bpm)])
                    .unwrap(),
            ));
            if bpm == 300. {
                e.set_rate(0, 0.5).unwrap();
            }
            e.sync(1).unwrap();
            e.render(&mut vec![[0.; 2]; 5000], 8000);
            assert_eq!(e.master_deck, Some(0));
            assert_eq!(e.decks[0].position, if bpm == 300. { 2500. } else { 5000. });
            let b = &mut e.decks[1];
            assert!(b.playing);
            if bpm != 300. {
                assert!(b.synced && b.sync_loss.is_none());
                assert!((b.rate - 120. / bpm).abs() < 1e-6);
                assert!((b.position - (4000. + 1000. * 120. / bpm)).abs() < 1e-6);
            } else {
                assert!(!b.synced && b.sync_loss == Some(super::RANGE_ERROR));
                assert!(super::bounded_rate(b.rate).is_some());
                b.stop();
                assert!(b.sync_loss.is_none());
            }
        }
    }
}

#[cfg(test)]
mod relaunch;
