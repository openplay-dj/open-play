use super::*;
use crate::checks::recovery::{fixture_wav, settle};

fn pointer(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        },
    ]
}

fn key(key: Key, pressed: bool) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

#[test]
fn scratch_waveform_drag_and_keyboard_keep_release_ownership() {
    let path = std::env::temp_dir().join(format!(
        "openplay-waveform-scratch-{}.wav",
        std::process::id()
    ));
    std::fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.audio.edit(|e| {
        e.decks[3].seek(0.5);
        e.decks[3].rate = 1.2;
    });
    let ctx = Context::default();
    style(&ctx);
    let mut now = 0.;
    let mut frame = |app: &mut Studio, focused, events| {
        now += 0.02;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1084., 700.))),
                time: Some(now),
                focused,
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
    };
    frame(&mut app, true, vec![]);
    let start = pos2(542., 178.);
    let end = start - vec2(250., 0.);
    frame(&mut app, true, pointer(start, true, Modifiers::SHIFT));
    assert!(app.scratch.active(3), "{}", app.message);
    frame(
        &mut app,
        true,
        vec![Event::PointerMoved(start - vec2(120., 0.))],
    );
    frame(
        &mut app,
        true,
        pointer(pos2(end.x, 500.), false, Modifiers::NONE),
    );
    assert!(!app.scratch.active(3));
    // Four seconds over 1000 points at +20%, with Shift sampled on press.
    let moved = app.audio.edit(|e| e.decks[3].position);
    assert!((moved - 5.12 * 8000.).abs() < 1., "{moved}");
    frame(&mut app, true, vec![]);
    frame(&mut app, true, key(Key::ArrowLeft, true));
    assert!(app.scratch.active(3), "keyboard focus lost");
    frame(&mut app, true, vec![]);
    frame(&mut app, true, key(Key::ArrowLeft, false));
    assert!(!app.scratch.active(3));
    let after = app.audio.edit(|e| e.decks[3].position);
    assert!(after < moved);
    frame(&mut app, true, pointer(start, true, Modifiers::NONE));
    assert!(app.scratch.active(3));
    frame(&mut app, false, vec![]);
    assert!(!app.scratch.active(3));
    frame(&mut app, true, pointer(start, false, Modifiers::NONE));
    frame(&mut app, true, pointer(start, true, Modifiers::NONE));
    assert!(app.scratch.active(3));
    app.unload(3);
    frame(&mut app, true, pointer(end, false, Modifiers::NONE));
    assert!(!app.scratch.active(3));
    assert!(
        app.audio
            .edit(|e| e.decks[3].track.is_none() && e.decks.iter().all(|d| !d.playing))
    );
}

#[test]
fn scratch_tempo_circle_still_clicks_and_rotates_two_deck() {
    let path = std::env::temp_dir().join(format!("openplay-spin-{}.wav", std::process::id()));
    std::fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(2, None, false).unwrap();
    app.import(vec![path.clone()], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.audio.edit(|e| e.decks[0].seek(0.5));
    let ctx = Context::default();
    let mut time = 0.;
    let mut frame = |app: &mut Studio, events| {
        time += 0.02;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 400.))),
                time: Some(time),
                focused: true,
                events,
                ..Default::default()
            },
            |ctx| {
                release_stale(ctx, app);
                let state = app.snapshot();
                CentralPanel::default().show(ctx, |ui| {
                    tempo::controls(ui, app, 0, &state.decks[0], r(50., 50., 600., 94.));
                });
            },
        );
    };
    frame(&mut app, vec![]);
    let start = pos2(600., 97.);
    let end = pos2(570., 127.);
    let before = app.pitch[0];
    frame(&mut app, pointer(start, true, Modifiers::NONE));
    frame(&mut app, pointer(start, false, Modifiers::NONE));
    let range = app.pitch[0];
    assert_ne!(before, range);
    frame(&mut app, pointer(start, true, Modifiers::NONE));
    frame(&mut app, vec![Event::PointerMoved(end)]);
    assert!(app.scratch.active(0), "{}", app.message);
    frame(&mut app, pointer(end, false, Modifiers::NONE));
    assert!(!app.scratch.active(0));
    assert_eq!(range, app.pitch[0]);
    let pos = app.audio.edit(|e| e.decks[0].position);
    assert!((pos - (5. + 60. / 45. / 4.) * 8000.).abs() < 1., "{pos}");
}
