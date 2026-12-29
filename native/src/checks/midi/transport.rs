use super::*;
use egui::{Key, Modifiers};
use std::{fs, path::PathBuf};

struct FixtureDir(PathBuf);

impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup(name: &str) -> (Studio, Context, impl FnMut(&[u8]) -> bool, FixtureDir) {
    let dir = std::env::temp_dir().join(format!("openplay-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = FixtureDir(dir);
    let mut app = Studio::new(4, None, false).unwrap();
    let paths = (0..4)
        .map(|d| {
            let path = dir.0.join(format!("{d}.wav"));
            fs::write(&path, recovery::fixture_wav()).unwrap();
            path
        })
        .collect();
    app.import(paths, true);
    recovery::settle(&mut app);
    assert!(!app.audible && app.loaded.iter().all(Option::is_some));
    let (input, send) = simulated(Mapping::HerculesTransport);
    app.midi.select(Some(input));
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    (app, ctx, send, dir)
}

fn keyboard_cue(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn playing(app: &Studio) -> [bool; 4] {
    app.audio.edit(|e| e.decks.each_ref().map(|d| d.playing))
}

#[test]
fn midi_transport_cue_release_latch_and_disconnect() {
    let (mut app, ctx, mut send, _dir) = setup("cue-owner");

    assert!(send(&[0x91, 6, 127]));
    frame(&mut app, &ctx, vec![]);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 512], 8000));
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| {
        let a = &e.decks[0];
        a.auditioning() && a.position > 0.
    }));
    assert!(send(&[0x81, 6, 64]));
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false; 4]);
    assert_eq!(app.audio.edit(|e| e.decks[0].position), 0.);
    assert!(app.library.history().is_empty());

    send(&[0x92, 6, 127]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| e.decks[1].auditioning()));
    send(&[0x92, 7, 127]);
    send(&[0x92, 7, 127]);
    frame(&mut app, &ctx, vec![]);
    send(&[0x92, 7, 0]);
    send(&[0x92, 6, 0]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false, true, false, false]);
    assert!(!app.audio.edit(|e| e.decks[1].auditioning()));
    assert_eq!(app.library.history().len(), 1);
    send(&[0x92, 7, 127]);
    send(&[0x82, 7, 0]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false; 4]);

    // Keyboard Cue on B and MIDI Cue on A have independent release owners.
    app.act(1, engine::Deck::stop);
    frame(&mut app, &ctx, vec![keyboard_cue(Key::K, true)]);
    send(&[0x91, 6, 127]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [true, true, false, false]);
    app.disconnect_midi();
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false, true, false, false]);
    assert!(app.audio.edit(|e| e.decks[1].auditioning()));
    frame(&mut app, &ctx, vec![keyboard_cue(Key::K, false)]);
    assert_eq!(playing(&app), [false; 4]);
    assert_eq!(app.library.history().len(), 1);
}

#[test]
fn midi_transport_stop_and_replacement_retire_pending_input() {
    let (mut app, ctx, mut send, _dir) = setup("cue-replace");
    let original = app.loaded[0].clone().unwrap();
    send(&[0x91, 6, 127]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| e.decks[0].auditioning()));
    send(&[0x91, 7, 127]);
    app.stop_all();
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false; 4]);
    send(&[0x81, 7, 0]);
    frame(&mut app, &ctx, vec![]);

    // Keep an old Play in the input queue across a complete A source change.
    send(&[0x91, 7, 127]);
    app.request(2, 0);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0], app.loaded[2]);
    assert_ne!(app.loaded[0].as_ref().unwrap(), &original);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(playing(&app), [false; 4]);
    assert!(app.library.history().is_empty());
    send(&[0x81, 7, 0]);
    frame(&mut app, &ctx, vec![keyboard_cue(Key::I, true)]);
    assert!(app.audio.edit(|e| e.decks[0].auditioning()));
    send(&[0x91, 6, 0]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| e.decks[0].auditioning()));
    frame(&mut app, &ctx, vec![keyboard_cue(Key::I, false)]);
    assert_eq!(playing(&app), [false; 4]);
}

#[test]
fn midi_transport_deck_buttons_and_dropped_release() {
    let (mut app, ctx, mut send, _dir) = setup("button-loss");
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    for (status, n) in [(0x91, 3), (0x94, 9), (0x92, 12)] {
        assert!(send(&[status, n, 127]));
        send(&[status, n, 0]);
    }
    frame(&mut app, &ctx, vec![]);
    app.audio.edit(|e| {
        assert_eq!(e.decks[0].loop_beats, 2);
        assert!(e.decks[0].loop_range().is_some());
        assert!(e.decks[1].headphone && !e.decks[0].headphone);
    });
    send(&[0x94, 10, 127]);
    send(&[0x91, 3, 127]);
    send(&[0x95, 7, 127]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| e.decks[0].loop_range().is_none()));
    assert_eq!(playing(&app), [false, true, false, false]);
    send(&[0x91, 6, 127]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.audio.edit(|e| e.decks[0].auditioning()));
    for _ in 0..256 {
        send(&[0x91, 7, 127]);
    }
    send(&[0x91, 6, 0]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.midi.active().is_none());
    assert_eq!(playing(&app), [false, true, false, false]);
    app.stop_all();
}
