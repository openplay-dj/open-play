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
    let file = path.with_extension("json");
    assert!(!file.exists());
    std::fs::write(&file, r#"{"version":1,"rows":[]}"#).unwrap();
    let mut app = Studio::new(2, Some(file.clone()), false).unwrap();
    app.import(vec![path.clone()], true);
    settle(&mut app);

    app.audio.edit(|e| e.decks[0].seek(0.5));
    let mut ctx = Context::default();
    let mut time = 0.;
    let mut frame = |ctx: &Context, app: &mut Studio, events| {
        time += 0.02;
        ctx.run(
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
        )
    };
    frame(&ctx, &mut app, vec![]);
    let start = pos2(600., 97.);
    let end = pos2(570., 127.);
    let before = app.pitch[0];
    frame(&ctx, &mut app, pointer(start, true, Modifiers::NONE));
    frame(&ctx, &mut app, pointer(start, false, Modifiers::NONE));
    let range = app.pitch[0];
    assert_ne!(before, range);
    frame(&ctx, &mut app, pointer(start, true, Modifiers::NONE));
    frame(&ctx, &mut app, vec![Event::PointerMoved(end)]);
    assert!(app.scratch.active(0), "{}", app.message);
    frame(&ctx, &mut app, pointer(end, false, Modifiers::NONE));
    assert!(!app.scratch.active(0));
    assert_eq!(range, app.pitch[0]);
    let pos = app.audio.edit(|e| e.decks[0].position);
    assert!((pos - (5. + 60. / 45. / 4.) * 8000.).abs() < 1., "{pos}");

    for pressed in [true, false] {
        frame(
            &ctx,
            &mut app,
            vec![
                Event::PointerMoved(start),
                Event::PointerButton {
                    pos: start,
                    pressed,
                    button: PointerButton::Secondary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    frame(&ctx, &mut app, vec![]);
    let menu = frame(&ctx, &mut app, vec![]);
    let choice = menu
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "33 RPM" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("33 RPM option");
    for pressed in [true, false] {
        frame(&ctx, &mut app, pointer(choice, pressed, Modifiers::NONE));
    }
    assert_eq!(app.library.platter_speed as u8, 33);
    drop(app);
    ctx = Context::default();
    let mut app = Studio::new(2, Some(file.clone()), false).unwrap();
    app.import(vec![path.clone()], true);
    settle(&mut app);
    app.audio.edit(|e| e.decks[0].seek(0.5));
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, pointer(start, true, Modifiers::NONE));
    frame(&ctx, &mut app, vec![Event::PointerMoved(end)]);
    frame(&ctx, &mut app, pointer(end, false, Modifiers::NONE));
    let pos = app.audio.edit(|e| e.decks[0].position);
    assert!((pos - (5. + 60. / 33. / 4.) * 8000.).abs() < 1., "{pos}");
    drop(app);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(file).unwrap();
}

#[test]
fn orientation_vertical_drag_and_keys_release_on_axis_change() {
    let path = std::env::temp_dir().join(format!(
        "openplay-vertical-scratch-{}.wav",
        std::process::id()
    ));
    std::fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.library.vertical_waves = true;
    app.audio.edit(|e| e.decks[3].seek(0.5));
    let ctx = Context::default();
    style(&ctx);
    let mut now = 0.;
    let mut frame = |app: &mut Studio, events| {
        now += 0.02;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
                time: Some(now),
                focused: true,
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
    };
    let begin = pos2(1180., 145.);
    let side = begin + vec2(45., 0.);
    let position = |app: &Studio| app.audio.edit(|e| e.decks[3].display_position());
    frame(&mut app, vec![]);
    frame(&mut app, pointer(begin, true, Modifiers::SHIFT));
    assert!(app.scratch.active(3));
    frame(&mut app, vec![Event::PointerMoved(side)]);
    assert_eq!(position(&app), 40000.);
    frame(
        &mut app,
        pointer(side - vec2(0., 48.), false, Modifiers::NONE),
    );
    let moved = position(&app);
    assert!(!app.scratch.active(3));
    let height = (900. - 46.) * 0.235 - 2.;
    assert!(
        (moved - (5. + 48. * 0.4 / height) * 8000.).abs() < 1.,
        "{moved}"
    );
    frame(&mut app, vec![]);
    frame(&mut app, key(Key::ArrowDown, true));
    assert!(app.scratch.active(3));
    frame(&mut app, vec![]);
    frame(&mut app, key(Key::ArrowDown, false));
    assert!(position(&app) > moved);
    assert!(!app.scratch.active(3));
    frame(&mut app, pointer(begin, true, Modifiers::NONE));
    assert!(app.scratch.active(3));
    let before = position(&app);
    app.library.vertical_waves = false;
    frame(
        &mut app,
        pointer(begin + vec2(70., 20.), false, Modifiers::NONE),
    );
    assert!(!app.scratch.active(3));
    assert_eq!(position(&app), before);
    assert!(
        app.audio
            .edit(|e| e.decks.iter().all(|d| !d.playing && !d.scratching()))
    );
}
