mod manual;
mod save;
use super::*;
use std::io::Write;

fn setup(name: &str) -> (Studio, impl FnMut(&mut Studio, [u8; 3])) {
    let path =
        std::env::temp_dir().join(format!("openplay-pads-{name}-{}.wav", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(&recovery::fixture_wav())
        .unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.cue_output);
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    assert!(app.loaded.iter().all(Option::is_some));
    // All four decks reference the same row, so one grid edit applies to all.
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    (app, move |app: &mut Studio, bytes: [u8; 3]| {
        assert!(send(&bytes), "rejected {bytes:?}");
        app.poll_midi();
    })
}

#[test]
fn midi_pads_hot_cue_newest_hold_wins_and_play_latches() {
    let (mut app, mut note) = setup("hot");
    for pad in [0, 1] {
        app.audio.edit(|e| e.decks[0].seek(f64::from(pad) * 0.05));
        note(&mut app, [0x96, pad, 127]);
        note(&mut app, [0x96, pad, 0]);
        assert!(!app.audio.edit(|e| e.decks[0].playing));
    }
    assert_eq!(app.library.rows[0].cues[..2], [Some(0.), Some(0.5)]);
    note(&mut app, [0x96, 0, 127]);
    assert!(
        app.audio
            .edit(|e| e.decks[0].pitch_audition() && e.decks[0].position == 0.)
    );
    note(&mut app, [0x96, 1, 127]);
    note(&mut app, [0x86, 0, 64]);
    app.audio.edit(|e| {
        let a = &e.decks[0];
        assert!(a.playing && a.pitch_audition());
        assert_eq!(a.position, 4000.);
    });
    note(&mut app, [0x91, 7, 127]);
    note(&mut app, [0x91, 7, 0]);
    note(&mut app, [0x96, 1, 0]);
    app.audio.edit(|e| {
        assert!(e.decks[0].playing && !e.decks[0].pitch_audition());
        assert!(e.decks[1..].iter().all(|d| !d.playing));
    });
    note(&mut app, [0x96, 9, 127]);
    note(&mut app, [0x86, 9, 0]);
    assert_eq!(app.library.rows[0].cues[..2], [Some(0.), None]);
}

#[test]
fn midi_pads_pitch_select_and_disconnect_return_to_selected_cue() {
    let (mut app, mut note) = setup("pitch");
    app.audio.edit(|e| e.decks[1].seek(0.05));
    note(&mut app, [0x97, 0x49, 127]);
    note(&mut app, [0x87, 0x49, 0]);
    assert_eq!(app.pitch_cue, [0, 1, 0, 0]);
    assert_eq!(app.library.rows[0].cues[1], Some(0.5));
    assert!(!app.audio.edit(|e| e.decks[1].playing));
    note(&mut app, [0x97, 0x42, 127]);
    app.audio.edit(|e| {
        let b = &e.decks[1];
        assert!(b.pitch_audition() && b.key_lock);
        assert_eq!(b.key_shift, 2);
        e.render(&mut [[0.; 2]; 256], 8000);
        assert_eq!(e.decks[1].position, 4256.);
    });
    app.disconnect_midi();
    app.audio.edit(|e| {
        assert!(e.decks.iter().all(|d| !d.playing && !d.pitch_audition()));
        assert_eq!(e.decks[1].position, 4000.);
    });
    assert!(app.library.history().is_empty());
}

#[test]
fn midi_pads_auto_loop_toggles_eighth_and_whole_beat() {
    let (mut app, mut note) = setup("auto");
    for (pad, beats) in [(0x10, 0.125), (0x13, 1.)] {
        note(&mut app, [0x96, pad, 127]);
        note(&mut app, [0x86, pad, 0]);
        app.audio.edit(|e| {
            assert_eq!(e.decks[0].active_beats(), Some(beats));
            assert_eq!(e.decks[0].loop_range(), Some((0., 4000. * beats)));
            assert!(e.decks[1..].iter().all(|d| d.loop_range().is_none()));
        });
        note(&mut app, [0x96, pad, 127]);
        note(&mut app, [0x96, pad, 0]);
        assert!(app.audio.edit(|e| e.decks[0].loop_range().is_none()));
    }
    // Both banks share the same jump length. Forward four, halve, back two.
    for (pad, position) in [(0x17, 16000.), (0x15, 16000.), (0x54, 8000.)] {
        note(&mut app, [0x96, pad, 127]);
        note(&mut app, [0x86, pad, 0]);
        app.audio.edit(|e| {
            let a = &e.decks[0];
            assert_eq!(a.position, position);
            assert!(!a.rolling() && a.loop_range().is_none());
        });
    }
}

#[test]
fn midi_pads_roll_release_rejoins_advancing_clock() {
    let (mut app, mut note) = setup("roll");
    note(&mut app, [0x92, 7, 127]);
    note(&mut app, [0x92, 7, 0]);
    note(&mut app, [0x97, 0x50, 127]);
    app.audio.edit(|e| {
        assert_eq!(e.decks[1].roll_beats(), Some(0.125));
        // At 8 kHz and 120 BPM the audible window repeats every 500 frames.
        e.render(&mut [[0.; 2]; 1200], 8000);
    });
    note(&mut app, [0x87, 0x50, 64]);
    app.audio.edit(|e| {
        let b = &e.decks[1];
        assert!(b.playing && !b.rolling());
        assert_eq!(b.position, 1200.);
    });
    note(&mut app, [0x97, 0x53, 127]);
    assert_eq!(app.audio.edit(|e| e.decks[1].roll_beats()), Some(1.));
    app.disconnect_midi();
    assert!(
        app.audio
            .edit(|e| e.decks[1].playing && !e.decks[1].rolling())
    );
}

#[test]
fn midi_pads_edit_manual_loop_then_recall_after_exit() {
    let (mut app, mut send) = setup("manual");
    let mut pad = |app: &mut Studio, num: u8| {
        send(app, [0x96, num, 127]);
        send(app, [0x86, num, 0]);
    };
    pad(&mut app, 0x60);
    app.audio.edit(|e| e.decks[0].seek(0.1));
    pad(&mut app, 0x61);
    pad(&mut app, 0x61);
    send(&mut app, [0xb1, 9, 1]);
    for note in [0x65, 0x66, 0x62, 0x64, 0x65, 0x63] {
        send(&mut app, [0x96, note, 127]);
        send(&mut app, [0x86, note, 0]);
    }
    assert_eq!(app.library.rows[0].loops[1], Some([0., 1.001]));
    app.audio.edit(|e| {
        let deck = &e.decks[0];
        let (a, b) = deck.loop_range().unwrap();
        assert_eq!(a, 0.);
        assert!((b - 8008.).abs() < 1e-6);
        assert!(!deck.playing);
    });
}

#[test]
fn midi_pads_late_release_leaves_new_local_audition_alive() {
    let (mut app, mut send) = setup("ownership");
    app.hot_pad(0, 0, false);
    send(&mut app, [0x96, 0, 127]);
    assert!(app.hot_pad(0, 0, false));
    send(&mut app, [0x86, 0, 0]);
    app.disconnect_midi();
    assert!(app.audio.edit(|e| e.decks[0].pitch_audition()));
    app.release_pitch(0);
    assert!(!app.audio.edit(|e| e.decks[0].playing));
}

#[test]
fn midi_pads_keep_slot_across_local_play_and_reset_on_load() {
    let (mut app, mut send) = setup("slot");
    app.midi.full_loop_pads = true;
    for note in [0x65, 0x14] {
        send(&mut app, [0x96, note, 127]);
        send(&mut app, [0x86, note, 0]);
    }
    app.act(0, crate::engine::Deck::toggle);
    app.act(0, crate::engine::Deck::toggle);
    for _ in 0..4 {
        send(&mut app, [0x94, 9, 127]);
        send(&mut app, [0x84, 9, 0]);
    }
    app.audio.edit(|e| {
        assert_eq!(e.decks[0].active_beats(), Some(0.125));
        e.decks[0].resize_loop(true).unwrap();
    });
    send(&mut app, [0x96, 0x66, 127]);
    send(&mut app, [0x86, 0x66, 0]);
    assert_eq!(app.library.rows[0].loops[..2], [None, Some([0., 0.125])]);
    app.double(0);
    assert!(app.message.contains("Double ready"));
    send(&mut app, [0x96, 0x10, 127]);
    send(&mut app, [0x86, 0x10, 0]);
    send(&mut app, [0x96, 0x66, 127]);
    assert_eq!(
        app.library.rows[0].loops[..2],
        [Some([0., 0.0625]), Some([0., 0.125])]
    );
    for mapping in [Mapping::Hercules, Mapping::HerculesTransport] {
        let (_, mut send) = simulated(mapping);
        assert!(!send(&[0x96, 8, 127]));
    }
}
