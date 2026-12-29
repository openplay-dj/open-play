use crate::engine::{Engine, tests::track};
use std::sync::Arc;

#[test]
fn paused_seek_and_cue_preserve_warped_group_tempo() {
    let mut e = Engine::default();
    for i in [0, 3] {
        e.decks[i].load(track(8000, 120., |_| [0.1; 2]));
    }
    let d = &mut e.decks[3];
    let warped = d.grid.as_ref().unwrap().warped([(16000., 150.)]).unwrap();
    d.grid = Some(Arc::new(warped));
    e.decks[0].toggle();
    e.sync(3).unwrap();
    e.decks[0].pause();
    e.transport_changed();
    assert_eq!(e.master_deck, None);

    e.decks[3].seek(0.75);
    e.transport_changed();
    assert_eq!(e.decks[3].rate, 0.8);
    e.decks[3].toggle();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(3));
    assert_eq!(e.decks[3].rate, 0.8);
    assert_eq!(e.decks[0].rate, 1.);

    e.decks[3].cue_down();
    e.transport_changed();
    assert_eq!(e.master_deck, None);
    assert_eq!(e.decks[3].position, 0.);
    assert_eq!(e.decks[3].rate, 1.);
    e.set_rate(0, 1.125).unwrap();
    e.decks[3].toggle();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(3));
    assert_eq!(e.decks[3].rate, 1.125);
    assert_eq!(e.decks[0].rate, 1.125);
}
