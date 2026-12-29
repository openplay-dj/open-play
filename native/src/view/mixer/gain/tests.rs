use super::*;

fn shared_track(name: &str) -> (Context, Studio) {
    let ctx = Context::default();
    crate::view::style(&ctx);
    let mut app = Studio::new(4, None, false).unwrap();
    let dir = std::env::temp_dir().join(format!("openplay-gain-{name}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("shared.wav");
    std::fs::write(&file, crate::checks::recovery::fixture_wav()).unwrap();
    app.import(vec![file; 2], true);
    crate::checks::recovery::settle(&mut app);
    std::fs::remove_dir_all(dir).unwrap();
    (ctx, app)
}

#[test]
fn track_gain_arrows_are_fine_only_on_the_focused_slider() {
    let (ctx, mut app) = shared_track("arrows");
    let mut draw = |events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 320.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| controls(ui, &mut app, 0));
            },
        );
        let db = app.gain_info(0).unwrap().db;
        assert_eq!(db, app.gain_info(1).unwrap().db);
        db
    };
    let arrow = |key, modifiers| {
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key,
                pressed,
                physical_key: None,
                repeat: false,
                modifiers,
            })
            .collect()
    };
    assert_eq!(draw(arrow(Key::ArrowUp, Modifiers::SHIFT)), 0.);
    let pos = pos2(52., 26.);
    for pressed in [true, false] {
        draw(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    let base = draw(vec![]);
    let check = |db: f32, offset: f32| {
        assert!(
            (db - base - offset).abs() < 0.0001,
            "{db} vs {base} + {offset}"
        )
    };
    check(draw(arrow(Key::ArrowUp, Modifiers::NONE)), 0.1);
    check(draw(arrow(Key::ArrowLeft, Modifiers::SHIFT)), 0.09);
    check(draw(vec![]), 0.09);
    check(draw(arrow(Key::ArrowRight, Modifiers::COMMAND)), 0.09);
    check(draw(arrow(Key::ArrowDown, Modifiers::CTRL)), 0.09);
    check(draw(arrow(Key::ArrowRight, Modifiers::SHIFT)), 0.1);
    check(draw(arrow(Key::ArrowDown, Modifiers::NONE)), 0.);
}

#[test]
fn track_gain_shortcuts_never_apply_pointer_gain_to_the_shared_file() {
    let (ctx, mut app) = shared_track("reset");
    let draw = |app: &mut Studio, x: f32, down: Option<bool>, modifiers| {
        let pos = pos2(x, 26.);
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = down {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
        }
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 320.))),
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| controls(ui, app, 0));
            },
        );
        let value = app.gain_info(0).unwrap().db;
        assert_eq!(app.gain_info(1).unwrap().db, value);
        value
    };
    let gesture = |app: &mut Studio, modifiers, expected| {
        draw(app, 80., None, Modifiers::NONE);
        assert_eq!(draw(app, 80., Some(true), modifiers), expected);
        // Release the modifier, move to the other end, then release the pointer.
        assert_eq!(draw(app, 18., None, Modifiers::NONE), expected);
        assert_eq!(draw(app, 18., Some(false), Modifiers::NONE), expected);
    };
    app.set_track_gain(0, -4.);
    gesture(&mut app, Modifiers::ALT, -4.);
    assert!(app.message.contains("Enable Auto Gain"));
    gesture(&mut app, Modifiers::COMMAND, 0.);

    app.library.edit_row(0).level = None;
    app.set_auto_gain(true, 92);
    app.set_track_gain(0, -3.);
    gesture(&mut app, Modifiers::ALT, -3.);
    assert!(app.message.contains("measurable loudness"));

    app.library.edit_row(0).level = Some(crate::loudness::Level {
        lufs: Some(-9.),
        peak: 0.8,
    });
    app.set_track_gain(0, 3.);
    gesture(&mut app, Modifiers::ALT | Modifiers::CTRL, -6.);
    gesture(&mut app, Modifiers::CTRL, 0.);
}
