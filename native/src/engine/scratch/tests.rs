use crate::engine::{Engine, tests::track};
use std::sync::Arc;

#[test]
fn scratch_paused_stereo_and_monitor_share_audio_and_stop_without_restart() {
    let source = track(8000, 120., |i| {
        let v = i as f32 / 32768.;
        [v, -v]
    });
    let mut e = Engine {
        master: 1.,
        cue_mix: 0.,
        ..Default::default()
    };
    e.decks[3].load(source.clone());
    e.decks[3].gain = 1.;
    e.decks[3].headphone = true;
    e.begin_scratch(3).unwrap();
    e.decks[3].scratch_to(1., -1.);
    let mut out = [[0.; 2]; 64];
    let mut phones = out;
    e.render_with_cue(&mut out, &mut phones, 8000);
    assert_eq!(out, phones);
    let value = (8000. - 32.) / 32768.;
    assert_eq!(out[32], [value, -value]);
    assert!(!e.decks[3].playing);
    e.decks[3].scratch_to(1., 1.);
    e.render(&mut out[..7], 8000);
    e.render(&mut out[7..], 8000);
    assert_eq!(out[32][0], 8032. / 32768.);
    e.render(&mut [[0.; 2]; 1000], 8000);
    e.render(&mut out, 8000);
    assert_eq!(out, [[0.; 2]; 64]);
    assert!(e.decks[3].scratching());
    e.decks[3].scratch_to(1.25, 0.);
    e.decks[3].end_scratch();
    assert_eq!(e.decks[3].position, 10000.);
    assert!(Arc::ptr_eq(&source, e.decks[3].track.as_ref().unwrap()));
    e.begin_scratch(3).unwrap();
    e.decks[3].scratch_to(1., 1.);
    e.render(&mut out, 8000);
    e.decks[3].stop();
    e.decks[3].end_scratch();
    e.render(&mut out, 8000);
    assert_eq!(out, [[0.; 2]; 64]);
    assert!(!e.decks[3].playing);
}

#[test]
fn scratch_clock_handoff_keeps_tempo_and_manual_phase() {
    let mut e = Engine::default();
    let t = track(8000, 120., |_| [0.1; 2]);
    for deck in &mut e.decks {
        deck.load(t.clone());
        deck.toggle();
    }
    for d in 1..4 {
        e.sync(d).unwrap();
    }
    e.render(&mut [[0.; 2]; 128], 8000);
    e.begin_scratch(0).unwrap();
    assert_eq!(e.master_deck, Some(1));
    e.decks[0].scratch_to(1., 0.);
    e.render(&mut [[0.; 2]; 400], 8000);
    assert_eq!(e.decks[0].display_position(), 8000.);
    assert!(e.sync(0).is_err());
    e.decks[0].end_scratch();
    e.render(&mut [[0.; 2]; 80], 8000);
    assert!(e.decks[0].synced);
    for (i, d) in e.decks.iter().enumerate() {
        let expected = if i == 0 { 8080. } else { 608. };
        assert!(
            (d.position - expected).abs() < 0.001,
            "deck {i} at {}",
            d.position
        );
    }
}

#[test]
fn scratch_slip_wraps_underneath_and_only_manual_exit_drops_loop() {
    let mut e = Engine::default();
    let d = &mut e.decks[2];
    d.load(track(8000, 120., |_| [0.4; 2]));
    d.set_loop_beats(1).unwrap();
    d.toggle_loop().unwrap();
    d.set_slip(true);
    d.toggle();
    e.begin_scratch(2).unwrap();
    e.decks[2].scratch_to(1.5, 0.);
    e.render(&mut [[0.; 2]; 4100], 8000);
    let d = &mut e.decks[2];
    d.end_scratch();
    assert!((d.position - 100.).abs() < 0.001);
    assert!(d.loop_range().is_some());
    d.set_slip(false);
    e.begin_scratch(2).unwrap();
    e.decks[2].scratch_to(1.5, 0.);
    e.decks[2].end_scratch();
    assert_eq!(e.decks[2].position, 12000.);
    assert!(e.decks[2].loop_range().is_none());
    e.begin_scratch(2).unwrap();
    let d = &mut e.decks[2];
    d.load(track(8000, 120., |_| [-0.2; 2]));
    d.scratch_to(1., 1.);
    d.end_scratch();
    assert_eq!(d.position, 0.);
    assert!(!d.playing);
}

#[test]
fn scratch_leader_reclaims_clock_before_armed_follower_launch() {
    let mut e = Engine::default();
    e.decks[3].load(track(8000, 120., |_| [0.1; 2]));
    e.decks[3].toggle();
    e.decks[0].load(track(8000, 96., |_| [0.2; 2]));
    e.sync(0).unwrap();
    e.begin_scratch(3).unwrap();
    e.decks[3].scratch_to(1.125, 0.);
    e.render(&mut [[0.; 2]; 64], 8000);
    assert_eq!(e.master_deck, None);
    assert!(e.decks[0].armed && !e.decks[0].playing);
    e.decks[3].end_scratch();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(3));
    assert_eq!(e.decks[3].position, 9000.);
    assert!(e.decks[0].armed && e.decks[0].synced);
    assert_eq!(e.decks[0].position, 0.);

    // D released a quarter beat past the downbeat. A should enter a quarter
    // of its own 5,000-frame beat in, then advance at 120 / 96.
    e.decks[0].toggle();
    e.render(&mut [[0.; 2]; 100], 8000);
    assert_eq!(e.master_deck, Some(3));
    assert!(e.decks[0].synced && !e.decks[0].armed);
    assert!((e.decks[0].position - 1375.).abs() < 0.001);
    assert!((e.decks[3].position - 9100.).abs() < 0.001);
}
