use crate::engine::{Engine, tests::track};
use std::sync::Arc;

#[test]
fn reverse_play_from_zero_renders_last_to_first_and_cue_returns() {
    let mut e = Engine {
        master: 1.,
        equal_power: false,
        ..Engine::default()
    };
    let d = &mut e.decks[3];
    d.gain = 1.;
    d.load(track(8000, 120., |i| [i as f32 / 32000., 0.]));
    e.toggle_reverse(3).unwrap();
    let d = &mut e.decks[3];
    assert!(!d.playing && d.position == 0.);
    d.toggle();
    let mut out = vec![[0.; 2]; 24001];
    e.render(&mut out, 8000);
    for (i, frame) in out[..24000].iter().enumerate() {
        assert!(
            (frame[0] - (23999 - i) as f32 / 32000.).abs() < 1e-5,
            "{i} {:?}",
            frame
        );
    }
    assert_eq!(out[24000], [0.; 2]);
    let d = &mut e.decks[3];
    assert_eq!(d.position, 0.);
    assert!(!d.playing);
    d.cue_down();
    e.render(&mut out[..60], 8000);
    let d = &mut e.decks[3];
    assert!(d.auditioning() && d.position == 23940.);
    d.cue_up();
    assert!(!d.playing && d.position == 0.);
    d.toggle();
    d.seek(1.);
    assert!(d.playing);
    d.seek(0.);
    assert!(!d.playing);
}

#[test]
fn reversal_keeps_the_source_and_hands_off_the_clock_only_on_success() {
    let mut e = Engine::default();
    for d in &mut e.decks {
        d.load(track(8000, 120., |_| [0.1; 2]));
        d.position = 8000.;
        d.toggle();
    }
    e.select_master(0).unwrap();
    for i in 1..4 {
        e.sync(i).unwrap();
    }
    let audio = e.decks[0].track.clone().unwrap();
    e.decks[0].begin_roll(1.).unwrap();
    assert!(e.toggle_reverse(0).is_err());
    assert_eq!(e.master_deck, Some(0));
    assert!(!e.decks[0].reverse && e.decks[0].playing);
    e.decks[0].end_roll();
    e.toggle_reverse(0).unwrap();
    assert_eq!(e.decks[0].position, 8000.);
    assert_eq!(e.master_deck, Some(1));
    assert!(e.sync(0).is_err() && e.select_master(0).is_err());
    assert!(e.toggle_reverse(0).is_err());
    assert!(e.decks[0].reverse && e.decks[0].playing);
    e.render(&mut [[0.; 2]; 112], 8000);
    assert_eq!(e.decks[0].position, 7888.);
    for d in &e.decks[1..] {
        assert!((d.position - 8112.).abs() < 1e-6);
    }
    e.toggle_reverse(0).unwrap();
    e.render(&mut [[0.; 2]; 112], 8000);
    assert_eq!(e.decks[0].position, 8000.);
    assert!(Arc::ptr_eq(&audio, e.decks[0].track.as_ref().unwrap()));
    assert!(!e.decks[0].synced);
}

#[test]
fn reverse_loops_and_repeats_keep_overshoot_and_double_the_direction() {
    let mut e = Engine::default();
    let d = &mut e.decks[0];
    d.load(track(8000, 120., |_| [0.15; 2]));
    d.recall_loop(0.5, 1.0).unwrap();
    d.repeat = true;
    e.toggle_reverse(0).unwrap();
    let d = &mut e.decks[0];
    d.rate = 1.25;
    d.toggle();
    e.render(&mut [[0.; 2]; 3202], 8000);
    assert_eq!(e.decks[0].position, 7997.5);
    let d = &mut e.decks[0];
    d.toggle_loop().unwrap();
    d.seek(0.5 / 24000.);
    e.render(&mut [[0.; 2]; 20], 8000);
    assert_eq!(e.decks[0].position, 23975.5);
    e.double(0, 1).unwrap();
    assert!(e.decks[1].reverse && e.decks[1].repeat);
    e.decks[0].load(track(8000, 120., |_| [0.; 2]));
    assert!(!e.decks[0].reverse && !e.decks[0].playing);
}

#[test]
fn reverse_roll_rejoins_a_backwards_loop_without_skipping_a_frame() {
    let mut e = Engine {
        master: 1.,
        equal_power: false,
        ..Engine::default()
    };
    let d = &mut e.decks[0];
    d.gain = 1.;
    d.load(track(8000, 120., |i| [i as f32 / 32000., 0.]));
    d.recall_loop(0.5, 1.5).unwrap();
    e.toggle_reverse(0).unwrap();
    let d = &mut e.decks[0];
    d.position = 8000.;
    d.toggle();
    d.begin_roll(0.25).unwrap();
    let mut out = vec![[0.; 2]; 4200];
    e.render(&mut out, 8000);
    for i in [0, 150, 1200, 4160] {
        assert!((out[i][0] - (7999 - i % 1000) as f32 / 32000.).abs() < 1e-5);
    }
    let d = &mut e.decks[0];
    d.end_roll();
    assert_eq!(d.position, 11800.);
    e.render(&mut out[..20], 8000);
    assert!((out[19][0] - 11780. / 32000.).abs() < 1e-5);
}

#[test]
fn reversal_fade_respects_both_manual_loop_edges() {
    let mut e = Engine::default();
    let d = &mut e.decks[0];
    d.load(track(8000, 120., |i| {
        if (4000..8000).contains(&i) {
            [0.; 2]
        } else {
            [0.9; 2]
        }
    }));
    d.recall_loop(0.5, 1.0).unwrap();
    d.position = 7998.;
    d.toggle();
    e.toggle_reverse(0).unwrap();
    let mut block = [[0.; 2]; 100];
    e.render(&mut block, 8000);
    assert_eq!(e.master_peak, 0., "leak past OUT");
    e.decks[0].position = 4002.;
    e.toggle_reverse(0).unwrap();
    e.render(&mut block, 8000);
    assert_eq!(e.master_peak, 0., "leak before IN");
}
