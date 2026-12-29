mod banks;
mod browse;
mod jog;
mod mixer;
mod pads;
mod sync;
mod transport;
use super::*;
use studio::midi::{Mapping, simulated};

fn rates(app: &Studio) -> [f64; 4] {
    app.audio.edit(|e| e.decks.each_ref().map(|d| d.rate))
}

fn expect(app: &Studio, a: f64, b: f64) {
    let actual = rates(app);
    for (n, want) in [a, b, 1., 1.].into_iter().enumerate() {
        assert!(
            (actual[n] - want).abs() < 1e-8,
            "deck {n}, expected {want}, got {actual:?}"
        );
    }
}

#[test]
fn midi_tempo_link_relative_takeover_and_replacement() {
    let dir = std::env::temp_dir().join(format!("openplay-pickup-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let paths = (0..4)
        .map(|d| {
            let p = dir.join(format!("{d}.wav"));
            std::fs::write(&p, recovery::fixture_wav()).unwrap();
            p
        })
        .collect();
    app.import(paths, true);
    recovery::settle(&mut app);
    for (i, bpm) in [120., 100., 124., 128.].into_iter().enumerate() {
        app.change_grid(
            i,
            studio::timing::Timing {
                fixed: Some(bpm),
                ..Default::default()
            },
        );
    }
    let (input, mut send) = simulated(Mapping::Hercules);
    assert!(!send(&[0x91, 7, 127]) && !send(&[0x92, 6, 127]));
    app.midi.select(Some(input));
    let mut signal = |app: &mut Studio, ch: u8, value: Option<u16>| {
        if let Some(raw) = value {
            assert!(send(&[0xb0 + ch, 8, (raw >> 7) as u8]));
            assert!(send(&[0xb0 + ch, 40, (raw & 127) as u8]));
        } else {
            assert!(send(&[0x90 + ch, 5, 127]));
            assert!(send(&[0x90 + ch, 5, 0]));
        }
        frame(app, &ctx, vec![]);
    };
    app.act(0, engine::Deck::toggle);
    signal(&mut app, 2, None);
    app.act(1, engine::Deck::toggle);
    signal(&mut app, 2, Some(8192));
    expect(&app, 1., 1.2);
    // Inverted 14-bit preset, with an 8% physical range and an expanded GUI.
    signal(&mut app, 2, Some(7168));
    let shared = 1.21 / 1.2;
    expect(&app, shared, 1.21);
    signal(&mut app, 5, None);
    assert!(app.midi.relative(1));
    expect(&app, shared, 1.21);
    signal(&mut app, 2, Some(6144));
    expect(&app, shared, 1.22);
    signal(&mut app, 5, Some(8192));
    signal(&mut app, 2, Some(8192));
    expect(&app, shared, 1.22);
    signal(&mut app, 2, Some(7168));
    expect(&app, shared, 1.23);
    signal(&mut app, 5, None);
    assert!(!app.midi.relative(1));
    expect(&app, shared, 1.01);

    app.act(1, engine::Deck::toggle);
    signal(&mut app, 2, None);
    signal(&mut app, 5, None);
    signal(&mut app, 2, Some(6144));
    expect(&app, shared, 1.22);
    app.request(2, 1);
    recovery::settle(&mut app);
    expect(&app, shared, 1.02);
    assert!(!app.midi.relative(1));
    assert!(app.audio.edit(|e| !e.decks[1].playing));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "MIDI controls…");
    recovery::click_label(&mut app, &ctx, "Disconnect");
    assert!(app.midi.active().is_none());
    expect(&app, shared, 1.02);
    app.stop_all();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn midi_tempo_pitch_bend_cannot_cross_load_stop_or_hidden_decks() {
    let mut app = Studio::new(4, None, false).unwrap();
    let (input, mut send) = simulated(Mapping::PitchBend);
    app.midi.select(Some(input));
    app.loaded[3] = Some("d.wav".into());
    assert!(!send(&[0xe3, 128, 64]));
    assert!(!send(&[0x91, 7, 127]));
    assert!(!send(&[0xb2, 8, 64]));
    assert!(send(&[0xe3, 0, 96]));
    app.poll_midi();
    assert_eq!(rates(&app), [1.; 4]);
    assert!(app.message.contains("pick it up"));
    send(&[0xe3, 0, 64]);
    send(&[0xe3, 0, 32]);
    app.poll_midi();
    assert_eq!(rates(&app), [1., 1., 1., 0.96]);
    send(&[0xe3, 0, 64]);
    app.stop_all();
    app.poll_midi();
    assert_eq!(rates(&app)[3], 0.96);
    app.set_count(2);
    send(&[0xe3, 0, 64]);
    app.poll_midi();
    assert_eq!(rates(&app)[3], 0.96);
    app.set_count(4);
    for _ in 0..257 {
        send(&[0xe3, 0, 64]);
    }
    app.poll_midi();
    assert!(app.midi.active().is_none());
    assert_eq!(rates(&app)[3], 0.96);
}

#[test]
fn revealing_decks_rejects_midi_queued_while_hidden() {
    let mut app = Studio::new(4, None, false).unwrap();
    let (input, mut send) = simulated(Mapping::PitchBend);
    app.midi.select(Some(input));
    app.loaded = ["a", "b", "c", "d"].map(|name| Some(name.into()));
    app.set_count(2);

    // Packets may arrive between the frame's MIDI poll and the layout click.
    let mut move_fader = |channel: u8| {
        assert!(send(&[0xe0 | channel, 0, 64]));
        assert!(send(&[0xe0 | channel, 0, 32]));
    };
    for d in 0..4 {
        move_fader(d);
    }
    app.set_count(4);
    app.poll_midi();
    assert_eq!(rates(&app), [0.96, 0.96, 1., 1.]);

    move_fader(2);
    move_fader(3);
    app.poll_midi();
    assert_eq!(rates(&app), [0.96; 4]);
}

#[test]
fn midi_pickup_after_natural_end_and_unrelated_master() {
    use std::sync::Arc;
    let mut app = Studio::new(4, None, false).unwrap();
    for (d, bpm) in [120., 100., 124.].into_iter().enumerate() {
        let track = Arc::new(media::Track {
            samples: vec![[0.; 2]; 80_000],
            rate: 8000,
            grid: grid::Grid::fixed(bpm, 0., 8000).map(Arc::new),
            key: None,
            tags: Default::default(),
            overview: vec![],
            detail: Default::default(),
        });
        app.loaded[d] = Some(format!("deck-{d}.wav").into());
        app.audio.edit(|e| e.decks[d].load(track));
    }
    let (input, mut send) = simulated(Mapping::Hercules);
    app.midi.select(Some(input));
    let mut move_b = |app: &mut Studio, raw: u16| {
        assert!(send(&[0xb2, 8, (raw >> 7) as u8]));
        assert!(send(&[0xb2, 40, (raw & 127) as u8]));
        app.poll_midi();
    };
    app.act(0, engine::Deck::toggle);
    app.sync_deck(1).unwrap();
    app.act(1, engine::Deck::toggle);
    move_b(&mut app, 8192);
    move_b(&mut app, 7168);
    let shared = 1.21 / 1.2;
    expect(&app, shared, 1.21);
    app.audio.edit(|e| {
        e.decks[0].seek(79_999. / 80_000.);
        e.render(&mut [[0.; 2]; 2], 8000);
        assert!(!e.decks[0].playing && e.decks[1].playing);
        assert_eq!(e.master_deck, Some(1));
    });
    app.act(2, engine::Deck::toggle);
    app.choose_master(2).unwrap();
    expect(&app, shared, 1.21);
    // B's physical position is +1%, but its linked rate was +21%.
    // One new tick after losing Sync must not jump to the physical position.
    move_b(&mut app, 7167);
    expect(&app, shared, 1.21);
    assert!(app.message.contains("pick it up"));
}
