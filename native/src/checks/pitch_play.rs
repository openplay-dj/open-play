use super::*;
use recovery::{click_label, fixture_wav, settle};

#[test]
fn pitch_play_on_d_returns_on_release_and_blur_without_touching_a_replacement() {
    let path = std::env::temp_dir().join(format!("openplay-pitch-pad-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.change_grid(
        3,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.audio.edit(|e| e.decks[3].seek(0.032));
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    click_label(&mut app, &ctx, "Pitch Play");

    // Shift selects an empty cue and snaps 320 ms to the next 500 ms mark.
    let b = tempo_controls::label(&frame(&mut app, &ctx, vec![]), "B +1");
    let modifiers = egui::Modifiers::SHIFT;
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![
                Event::PointerMoved(b),
                Event::PointerButton {
                    pos: b,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
            ],
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    pointer(&mut app, &ctx, b.x, b.y, false);
    assert_eq!(app.pitch_cue[3], 1, "{}", app.message);
    assert_eq!(app.library.rows[0].cues[1], Some(0.5));
    assert!(!app.audio.edit(|e| e.decks[3].playing));

    let press = |app: &mut Studio| {
        let c = tempo_controls::label(&frame(app, &ctx, vec![]), "C +2");
        pointer(app, &ctx, c.x, c.y, true);
        app.audio.edit(|e| {
            let d = &e.decks[3];
            assert!(
                d.playing && d.key_lock && d.key_shift == 2,
                "{}",
                app.message
            );
            assert_eq!(d.position, 4000.);
            e.render(&mut [[0.; 2]; 256], 8000);
            assert_eq!(e.decks[3].position, 4256.);
            assert!(e.peaks[3] > 0.);
            assert!(e.decks[..3].iter().all(|d| !d.playing && d.key_shift == 0));
        });
    };
    let returned = |app: &Studio| {
        app.audio.edit(|e| {
            let d = &e.decks[3];
            assert!(!d.playing);
            assert_eq!(d.position, 4000.);
        });
    };
    press(&mut app);
    pointer(&mut app, &ctx, 1., 1., false);
    returned(&app);

    press(&mut app);
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    returned(&app);
    pointer(&mut app, &ctx, 1., 1., false);

    // Space latches a pointer audition but must not latch its own key press.
    let space = |pressed| Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    press(&mut app);
    frame(&mut app, &ctx, vec![space(true)]);
    pointer(&mut app, &ctx, 1., 1., false);
    frame(&mut app, &ctx, vec![space(false)]);
    app.audio.edit(|e| {
        assert!(e.decks[3].playing && !e.decks[3].pitch_audition());
        e.decks[3].pause();
    });
    click_label(&mut app, &ctx, "Up");
    let a = tempo_controls::label(&frame(&mut app, &ctx, vec![]), "A +4");
    pointer(&mut app, &ctx, a.x, a.y, true);
    pointer(&mut app, &ctx, a.x, a.y, false);
    returned(&app);
    frame(&mut app, &ctx, vec![space(true)]);
    assert!(
        app.audio
            .edit(|e| e.decks[3].pitch_audition() && e.decks[3].key_shift == 4)
    );
    frame(&mut app, &ctx, vec![space(false)]);
    returned(&app);
    click_label(&mut app, &ctx, "Down");
    let e = tempo_controls::label(&frame(&mut app, &ctx, vec![]), "E -7");
    pointer(&mut app, &ctx, e.x, e.y, true);
    assert!(app.audio.edit(|e| e.decks[3].key_shift == -7));
    pointer(&mut app, &ctx, e.x, e.y, false);
    returned(&app);
    click_label(&mut app, &ctx, "Middle");
    // A stale release must not pause or rewind a new voice, even for the same file.
    press(&mut app);
    let epoch = app.deck_epoch[3];
    app.act(3, engine::Deck::pause);
    app.audio.edit(|e| {
        e.decks[2].seek(0.6);
        e.decks[2].set_pitch(true, -5).unwrap();
        e.decks[2].toggle();
    });
    app.double(3);
    assert_ne!(app.deck_epoch[3], epoch, "{}", app.message);
    pointer(&mut app, &ctx, 1., 1., false);
    app.audio.edit(|e| {
        let d = &e.decks[3];
        assert!(d.playing && d.muted && d.key_shift == -5);
        assert_eq!(d.position, 48000.);
    });
    app.stop_all();
}
