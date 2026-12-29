use crate::engine::{Engine, Grid, tests::track};
use std::sync::Arc;

#[test]
fn keyed_pad_excludes_the_sample_before_fractional_in() {
    let mut e = Engine::default();
    let d = &mut e.decks[3];
    d.load(track(8000, 120., |i| [if i == 4000 { 1. } else { 0. }; 2]));
    d.grid = Some(Arc::new(Grid::fixed(120., 0.5, 8000).unwrap()));
    d.position = 4500.;
    d.set_pitch(true, 0).unwrap();
    e.toggle_reverse(3).unwrap();
    e.decks[3].begin_slice(8, 1, 1).unwrap();
    let mut out = vec![[0.; 2]; 4000];
    e.render(&mut out, 8000);
    assert_eq!(e.peaks[3], 0., "frame 4000 precedes IN at 4000.5");
}

#[test]
fn keyed_pad_roll_keeps_fractional_phase_on_late_press() {
    let mut e = Engine::default();
    let d = &mut e.decks[1];
    d.load(track(8000, 120., |_| [0.; 2]));
    d.position = 9600.;
    d.set_pitch(true, 0).unwrap();
    d.toggle();
    d.begin_roll(0.25).unwrap();
    let pos = d.loop_position(d.grid.as_ref().unwrap());
    assert!((pos - 8600.).abs() < 1e-6, "late Roll entered at {pos}");
    e.render(&mut [[0.; 2]; 128], 8000);
    e.decks[1].end_roll();
    assert_eq!(e.decks[1].position, 9728.);
}

#[test]
fn keyed_pad_paused_roll_release_cannot_replay_an_old_slice() {
    let mut e = Engine::default();
    let d = &mut e.decks[3];
    d.load(track(8000, 120., |_| [0.5; 2]));
    d.set_pitch(true, 0).unwrap();
    d.begin_slice(8, 1, 1).unwrap();
    e.render(&mut [[0.; 2]; 32], 8000);
    assert!(e.peaks[3] > 0.);
    e.decks[3].begin_roll(0.25).unwrap();
    let mut idle = [[0.; 2]; 1024];
    e.render(&mut idle, 8000);
    assert!(idle[0][0] > idle[7][0] && idle[7][0] > 0.);
    assert!(idle[8..].iter().all(|&s| s == [0.; 2]));
    e.decks[3].end_roll();
    e.render(&mut idle, 8000);
    assert_eq!(e.peaks[3], 0., "paused release replays old audio");
}

#[test]
fn release_rejoins_the_unrolled_transport_across_a_warp_and_prior_loop() {
    let pair = || {
        let mut engine = Engine {
            master: 1.,
            ..Engine::default()
        };
        let a = &mut engine.decks[0];
        a.load(track(8000, 120., |i| {
            [if i < 1000 { 0.25 } else { -0.25 }, 0.]
        }));
        a.grid = a
            .grid
            .as_ref()
            .and_then(|g| g.warped([(4000., 125.)]))
            .map(Arc::new);
        a.toggle();
        let b = &mut engine.decks[1];
        b.load(track(16000, 120., |i| {
            [0., if i < 2000 { 0.5 } else { -0.5 }]
        }));
        b.set_loop_beats(2).unwrap();
        b.toggle_loop().unwrap();
        b.toggle();
        engine.sync(1).unwrap();
        engine
    };
    let (mut actual, mut reference) = (pair(), pair());
    for deck in &mut actual.decks[..2] {
        deck.begin_roll(0.25).unwrap();
        assert!(deck.begin_roll(128.).is_err() && deck.rolling());
    }
    let mut rolled = vec![[0.; 2]; 13_037];
    let mut plain = rolled.clone();
    actual.render(&mut rolled, 8000);
    reference.render(&mut plain, 8000);
    assert!(rolled.iter().all(|s| s[0] > 0. && s[1] > 0.));
    assert!(plain[13036].iter().all(|&x| x < 0.));
    assert_eq!(actual.master_deck, Some(0));
    assert!(actual.decks[1].synced);
    assert!((actual.decks[1].rate - 125. / 120.).abs() < 1e-7);
    assert_eq!(actual.decks[1].loop_range(), Some((0., 16000.)));
    for (a, b) in actual.decks[..2].iter_mut().zip(&reference.decks) {
        a.end_roll();
        assert!(!a.rolling());
        assert_eq!(a.position, b.position);
        assert_eq!(a.rate, b.rate);
    }
    actual.render(&mut rolled[..64], 8000);
    reference.render(&mut plain[..64], 8000);
    assert_eq!(rolled[0], rolled[13036]);
    assert_eq!(rolled[8..64], plain[8..64]);
}

#[test]
fn warped_roll_excludes_out_during_fractional_read() {
    let mut engine = Engine {
        master: 1.,
        ..Engine::default()
    };
    let deck = &mut engine.decks[0];
    deck.load(track(
        8000,
        120.,
        |i| if i == 8180 { [1.; 2] } else { [0.; 2] },
    ));
    let grid = deck.grid.as_ref().unwrap().warped([(3860., 115.)]).unwrap();
    deck.grid = Some(Arc::new(grid));
    deck.gain = 1.;
    deck.toggle();
    deck.begin_roll(2.).unwrap();

    // Resampling at 2x reads frame 8179.5 just before the two-beat OUT.
    let mut out = vec![[0.; 2]; 16363];
    engine.render(&mut out, 16000);
    assert_eq!(out[16359], [0.; 2]);
    assert_eq!(engine.master_peak, 0.);
    assert_eq!(engine.decks[0].position, 8181.5);
}

#[test]
fn reverse_roll_can_start_at_the_track_end() {
    let mut e = Engine::default();
    let d = &mut e.decks[2];
    d.load(track(8000, 120., |i| {
        [if i >= 23000 { 0.25 } else { 0. }; 2]
    }));
    e.toggle_reverse(2).unwrap();
    let d = &mut e.decks[2];
    d.toggle();
    assert_eq!(d.position, 24000.);
    d.begin_roll(0.25).unwrap();
    let mut out = [[0.; 2]; 1800];
    e.render(&mut out, 8000);
    assert!(out.iter().all(|s| s[0] > 0.));
    e.decks[2].end_roll();
    assert_eq!(e.decks[2].position, 22200.);
}
