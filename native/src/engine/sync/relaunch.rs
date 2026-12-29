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

#[test]
fn linked_master_handoff_keeps_the_outgoing_deck_in_time() {
    let mut e = Engine::default();
    for (deck, bpm) in e.decks.iter_mut().zip([120., 100., 90., 150.]) {
        deck.load(track(8000, bpm, |_| [0.1; 2]));
        deck.toggle();
    }
    e.sync(1).unwrap();
    e.sync(3).unwrap();
    e.render(&mut [[0.; 2]; 500], 8000);
    let positions = |e: &Engine| e.decks.each_ref().map(|d| d.position);
    let before = positions(&e);
    e.select_master(3).unwrap();
    e.set_rate(3, 0.9).unwrap();
    assert_eq!(positions(&e), before);
    assert_eq!(e.decks.each_ref().map(|d| d.rate), [1.125, 1.35, 1., 0.9]);
    assert!(e.decks[0].synced && e.decks[1].synced);
    e.decks[3].pause();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(0));
    assert!(e.decks[3].armed && !e.decks[3].playing);

    // Choosing an unrelated master must still release the previous members.
    e.select_master(2).unwrap();
    e.set_rate(2, 1.1).unwrap();
    assert!(e.decks.iter().all(|d| !d.synced && !d.armed));
    assert_eq!(e.decks.each_ref().map(|d| d.rate), [1.125, 1.35, 1.1, 0.9]);
}

#[test]
fn maintain_sync_on_load_rearms_only_current_members() {
    let mut e = Engine::default();
    for (deck, bpm) in e.decks.iter_mut().zip([120., 100., 90., 100.]) {
        deck.load(track(8000, bpm, |_| [0.1; 2]));
    }
    e.decks[0].toggle();
    for i in 1..4 {
        e.sync(i).unwrap();
    }
    e.decks[1].toggle();
    e.render(&mut [[0.; 2]; 500], 8000);
    e.decks[0].pause();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(1));
    e.unsync(2);
    let next = track(8000, 150., |_| [0.2; 2]);
    for i in [0, 2, 3] {
        e.decks[i].replace_paused(next.clone(), next.grid.clone(), i != 3);
        e.transport_changed();
    }
    assert_eq!(e.decks.each_ref().map(|d| d.rate), [0.8, 1.2, 1., 1.]);
    assert!(e.decks[0].armed && !e.decks[0].playing);
    assert!(!e.decks[2].synced && !e.decks[3].synced);
    assert!((e.decks[1].position - 600.).abs() < 1e-6);
    e.decks[0].toggle();
    e.render(&mut [[0.; 2]; 125], 8000);
    assert!((e.decks[0].position - 500.).abs() < 1e-6);
    assert!((e.decks[1].position - 750.).abs() < 1e-6);

    e.decks.iter_mut().for_each(super::Deck::pause);
    e.transport_changed();
    assert_eq!(e.master_deck, None);
    e.set_rate(0, 0.9).unwrap();
    e.decks[1].replace_paused(next.clone(), next.grid.clone(), true);
    e.transport_changed();
    assert_eq!(e.decks[1].rate, 0.9);
    assert!(e.decks[1].armed && !e.decks[1].playing);
    e.decks[0].replace_paused(next, None, true);
    e.transport_changed();
    assert!(!e.decks[0].synced && e.decks[0].sync_loss.is_some());
    assert_eq!(e.decks[0].rate, 1.);
}
