use super::{Arc, Engine, Grid};

impl Engine {
    pub fn install_grids(
        &mut self,
        affected: [bool; 4],
        grids: &mut [Option<Arc<Grid>>; 4],
    ) -> Result<(), &'static str> {
        for (deck, changed) in self.decks.iter().zip(affected) {
            if changed && deck.rolling() {
                return Err(
                    "Exit Slip loop or release the held Roll or Slicer pad before editing the grid.",
                );
            }
        }

        // The caller retires the old grids after releasing the audio lock.
        let mut exchange = |engine: &mut Engine| {
            for ((deck, grid), changed) in engine.decks.iter_mut().zip(&mut *grids).zip(affected) {
                if changed {
                    std::mem::swap(&mut deck.grid, grid);
                }
            }
        };
        exchange(self);
        if !self.grids_changed(affected) {
            exchange(self);
            return Err("This grid cannot keep an active loop. Shorten or exit the loop first.");
        }
        Ok(())
    }
}

#[test]
fn grid_edit_protects_active_loops() {
    use crate::engine::tests::track;
    let mut e = Engine::default();
    let candidates = |bpm| std::array::from_fn(|_| Grid::fixed(bpm, 0., 8000).map(Arc::new));
    for deck in &mut e.decks {
        deck.load(track(8000, 120., |_| [0.; 2]));
        deck.toggle();
    }
    for i in 1..4 {
        e.sync(i).unwrap();
    }
    // A's one-beat loop can expand, but D's two beats would cross EOF.
    e.decks[0].auto_pad(1.).unwrap();
    e.decks[3].position = 12_000.;
    e.decks[3].auto_pad(2.).unwrap();
    let before = e.decks.each_ref().map(|d| d.grid.clone().unwrap());
    let mut half = candidates(60.);
    let result = e.install_grids([true; 4], &mut half);
    assert_eq!(e.decks[3].loop_range(), Some((12_000., 20_000.)));
    assert!(result.is_err());
    assert_eq!(e.decks[0].loop_range(), Some((0., 4000.)));
    for (deck, old) in e.decks.iter().zip(&before) {
        assert!(Arc::ptr_eq(deck.grid.as_ref().unwrap(), old));
    }
    assert_eq!(e.master_deck, Some(0));
    assert!(e.decks[3].synced && e.decks[3].playing);
    assert_eq!(e.decks[3].position, 12_000.);
    let mut double = candidates(240.);
    e.install_grids([true; 4], &mut double).unwrap();
    assert_eq!(e.decks[0].loop_range(), Some((0., 2000.)));
    assert_eq!(e.decks[3].loop_range(), Some((12_000., 16_000.)));
    for (slot, old) in double.iter().zip(&before) {
        assert!(Arc::ptr_eq(slot.as_ref().unwrap(), old));
    }
    e.render(&mut [[0.; 2]; 4500], 8000);
    assert!((e.decks[3].position - 12_500.).abs() < 1e-7);
    assert_eq!(e.decks[0].position, 500.);
    e.decks[2].toggle_slice_loop(2, false).unwrap();
    assert!(e.install_grids([true; 4], &mut double).is_err());
    assert_eq!(e.decks[2].slice_domain(), Some(2));
    assert_eq!(e.decks[2].loop_range(), Some((4000., 8000.)));
    e.decks[2].toggle_slice_loop(2, false).unwrap();
    e.decks[1].begin_roll(1.).unwrap();
    assert!(e.install_grids([true; 4], &mut double).is_err());
    assert!(e.decks[1].rolling());
    e.decks[1].end_roll();
    e.decks[1].set_slip(true);
    e.decks[1].auto_pad(1.).unwrap();
    assert!(e.install_grids([true; 4], &mut double).is_err());
    assert!(e.decks[1].slip_loop());
}
