use super::{Deck, LoopRegion};

impl Deck {
    pub fn slice_domain(&self) -> Option<u8> {
        self.region?.slice.map(|(domain, _)| domain)
    }

    pub(in crate::engine) fn slice_start_beat(&self, domain: u8) -> Result<f64, &'static str> {
        if !matches!(domain, 2 | 4 | 8 | 16 | 32 | 64) {
            return Err("Choose a Slicer domain of 2, 4, 8, 16, 32 or 64 beats.");
        }
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before slicing.")?;
        if let Some((saved, first)) = self.region.and_then(|r| r.slice)
            && saved == domain
        {
            return Ok(first);
        }
        let width = f64::from(domain);
        let beat = grid.beat_at(self.position);
        Ok((beat / width).floor() * width)
    }

    pub(super) fn slice_region(
        &self,
        domain: u8,
        master: bool,
    ) -> Result<LoopRegion, &'static str> {
        let first = self.slice_start_beat(domain)?;
        let grid = self.grid.as_ref().ok_or("Set a beatgrid before slicing.")?;
        let rate = self.track.as_ref().ok_or("Load a track first.")?.rate;
        let length = self.frames();
        let start = LoopRegion::edge(grid.frame_at(first), length).max(0.);
        let end = LoopRegion::edge(grid.frame_at(first + f64::from(domain)), length).min(length);
        if !(start..end).contains(&self.position) || end - start < (f64::from(rate) * 0.001).max(1.)
        {
            return Err("Move inside a playable Slicer domain.");
        }
        // Keep the original eight pad positions even if the file clips the window.
        let span = grid.beat_at(end) - grid.beat_at(start);
        let beats =
            (span.round() >= 1. && (span - span.round()).abs() < 1e-9).then_some(span.round());
        if (self.synced || master) && beats.is_none() {
            return Err("A partial beat would break Sync. Choose a shorter domain or move inward.");
        }
        Ok(LoopRegion {
            start,
            end,
            beats,
            slice: Some((domain, first)),
        })
    }

    pub fn toggle_slice_loop(&mut self, domain: u8, master: bool) -> Result<(), String> {
        self.check_loop_edit()?;
        if self.rolling() || self.audition || self.scratching() {
            return Err("Release Slip loop, Cue or scratch before using Slicer Loop.".into());
        }
        if self.slice_domain() == Some(domain) {
            self.region = None;
        } else {
            self.region = Some(self.slice_region(domain, master)?);
            self.pending_in = None;
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn slicer_loop_clips_at_the_last_beat_without_changing_the_master() {
    use crate::engine::{Engine, tests::track};
    let mut engine = Engine::default();
    for (index, position) in [(0, 3_000.), (3, 19_000.)] {
        let deck = &mut engine.decks[index];
        deck.load(track(8000, 120., |_| [0.; 2]));
        deck.position = position;
        deck.toggle();
    }
    engine.sync(3).unwrap();
    let d = &mut engine.decks[3];
    d.toggle_slice_loop(4, false).unwrap();
    assert_eq!(d.loop_range(), Some((16_000., 24_000.)));
    assert_eq!(d.active_beats(), Some(2.));
    assert!(d.toggle_slice_loop(3, false).is_err());
    assert_eq!(d.slice_domain(), Some(4));
    engine.render(&mut [[0.; 2]; 5_099], 8000);
    assert_eq!(engine.master_deck, Some(0));
    assert_eq!(engine.decks[0].position, 8_099.);
    let d = &mut engine.decks[3];
    assert!(d.synced && (d.position - 16_099.).abs() < 1e-6);
    assert_eq!(d.slice_start_beat(4), Ok(4.));
    let before = d.position;
    d.toggle_slice_loop(4, false).unwrap();
    assert!(d.loop_range().is_none() && d.slice_domain().is_none());
    assert_eq!(d.position, before);
}
