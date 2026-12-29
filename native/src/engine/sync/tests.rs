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
