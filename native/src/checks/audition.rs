use super::*;

#[test]
fn space_only_latches_a_live_cue_once() {
    let file = std::env::temp_dir().join(format!("openplay-cue-{}.wav", std::process::id()));
    let mut input = std::fs::File::create_new(&file).unwrap();
    std::io::Write::write_all(&mut input, &recovery::fixture_wav()).unwrap();
    drop(input);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![file.clone()], true);
    recovery::settle(&mut app);
    std::fs::remove_file(file).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let space = |app: &mut Studio, mods| {
        let events = [true, false].map(|pressed| Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: mods,
        });
        frame(app, &ctx, events.to_vec());
    };
    let cue = |app: &mut Studio, down| pointer(app, &ctx, 32., 391., down);
    let playing = |app: &Studio| app.audio.edit(|e| e.decks[0].playing);
    let mark = app.audio.edit(|e| {
        e.decks[0].seek(0.25);
        e.decks[0].cue_position()
    });
    assert!(
        (mark - 20000.).abs() < 8.,
        "fixture grid shifted by more than 1 ms"
    );
    cue(&mut app, true);
    space(&mut app, egui::Modifiers::NONE);
    assert!(!playing(&app));
    cue(&mut app, false);
    cue(&mut app, true);
    assert!(app.held[0] && playing(&app));
    space(&mut app, egui::Modifiers::CTRL);
    assert!(app.held[0]);
    space(&mut app, egui::Modifiers::NONE);
    assert!(!app.held[0] && playing(&app));
    space(&mut app, egui::Modifiers::NONE);
    cue(&mut app, false);
    assert!(playing(&app));
    click(&mut app, &ctx, 32., 391.);
    assert!(!playing(&app));
    cue(&mut app, true);
    assert!(playing(&app));
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    assert!(!app.held[0] && !playing(&app));
    assert_eq!(app.audio.edit(|e| e.decks[0].position), mark);
    let ended = app.audio.edit(|e| {
        e.decks[0].cue_down();
        e.render(&mut vec![[0.; 2]; 61000], 8000);
        (e.decks[0].playing, e.decks[0].position)
    });
    assert_eq!(ended, (false, mark));
}

#[test]
fn cue_release_before_a_new_click_cannot_latch_the_old_audition() {
    let path = std::env::temp_dir().join(format!("openplay-cue-click-{}.wav", std::process::id()));
    std::fs::write(&path, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone()], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    pointer(&mut app, &ctx, 32., 391., true);
    assert!(app.held[0]);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 128], 8000));

    // The next frame can carry both edges, ending with the button down elsewhere.
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let other = pos2(2., 2.);
    frame(
        &mut app,
        &ctx,
        vec![
            button(pos2(32., 391.), false),
            Event::PointerMoved(other),
            button(other, true),
            Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let (playing, position) = app
        .audio
        .edit(|e| (e.decks[0].playing, e.decks[0].position));
    assert_eq!((playing, position), (false, 0.));
    assert!(!app.held[0]);
    assert!(app.library.history().is_empty());
}

#[test]
fn short_cue_tap_in_one_frame_returns_a_playing_deck_to_cue() {
    let path = std::env::temp_dir().join(format!("openplay-tapcue-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone()], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.act(0, engine::Deck::toggle);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 256], 8000));
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let pos = pos2(32., 391.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for _ in 0..2 {
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(pos), button(true), button(false)],
        );
        assert_eq!(
            app.audio
                .edit(|e| (e.decks[0].playing, e.decks[0].position)),
            (false, 0.)
        );
        assert!(!app.held[0]);
    }
}

#[test]
fn focused_cue_owns_its_key_until_release_blur_or_latch() {
    use egui::{Key, Modifiers};
    let path = std::env::temp_dir().join(format!("openplay-focuscue-{}.wav", std::process::id()));
    std::fs::write(&path, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let press = |key, pressed, modifiers| Event::Key {
        key,
        pressed,
        physical_key: Some(key),
        repeat: false,
        modifiers,
    };
    let space = |pressed| press(Key::Space, pressed, Modifiers::NONE);
    let enter = |pressed| press(Key::Enter, pressed, Modifiers::NONE);
    let check = |app: &Studio, d: usize, playing: bool, held: bool| {
        assert_eq!(app.held[d], held);
        assert_eq!(app.audio.edit(|e| e.decks[d].playing), playing);
    };
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 831., 579.);
    frame(
        &mut app,
        &ctx,
        vec![press(Key::Space, true, Modifiers::COMMAND), space(false)],
    );
    check(&app, 3, false, false);
    frame(&mut app, &ctx, vec![space(true)]);
    check(&app, 3, true, true);
    frame(
        &mut app,
        &ctx,
        vec![press(Key::Space, false, Modifiers::SHIFT)],
    );
    check(&app, 3, false, false);
    assert_eq!(app.audio.edit(|e| e.decks[3].position), 0.);
    frame(&mut app, &ctx, vec![enter(true)]);
    check(&app, 3, true, true);
    frame(&mut app, &ctx, vec![Event::WindowFocused(false)]);
    check(&app, 3, false, false);
    frame(&mut app, &ctx, vec![enter(false)]);
    assert!(app.library.history().is_empty());
    click(&mut app, &ctx, 831., 579.);
    frame(&mut app, &ctx, vec![space(true)]);
    check(&app, 3, true, true);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 1024], 8000));
    let before = app.audio.edit(|e| e.decks[3].position);
    click(&mut app, &ctx, 897., 579.);
    frame(&mut app, &ctx, vec![space(false)]);
    check(&app, 3, true, false);
    assert!(app.audio.edit(|e| e.decks[3].position) >= before);
    assert_eq!(app.library.history().len(), 1);
    app.stop_all();
    click(&mut app, &ctx, 32., 391.);
    frame(&mut app, &ctx, vec![enter(true)]);
    check(&app, 0, true, true);
    frame(&mut app, &ctx, vec![press(Key::W, true, Modifiers::NONE)]);
    frame(
        &mut app,
        &ctx,
        vec![enter(false), press(Key::W, false, Modifiers::NONE)],
    );
    check(&app, 0, true, false);
    app.stop_all();
}
