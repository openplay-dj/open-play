use super::*;
use recovery::{fixture_wav, settle};

#[test]
fn hot_pad_on_d_previews_at_press_and_commits_only_on_latch() {
    let path = std::env::temp_dir().join(format!("openplay-hot-pad-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.library.edit_row(0).cues[0] = Some(2.);
    app.audio.edit(|e| e.decks[3].seek(0.7));
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    frame(&mut app, &ctx, vec![]);
    let locate = |app: &mut Studio| tempo_controls::label(&frame(app, &ctx, vec![]), "A\n00:02.0");
    let press = |app: &mut Studio| {
        let a = locate(app);
        pointer(app, &ctx, a.x, a.y, true);
        let (playing, target, lock, peak, advanced) = app.audio.edit(|e| {
            let d = &e.decks[3];
            // The muted mix worker may already have consumed a block. Compare
            // the exact return point and measure progress under a single edit.
            let (playing, target, pos, lock) =
                (d.playing, d.checkpoint_position(), d.position, d.key_lock);
            e.render(&mut [[0.; 2]; 256], 8000);
            (playing, target, lock, e.peaks[3], e.decks[3].position - pos)
        });
        assert_eq!(
            (playing, target, lock),
            (true, 16000., false),
            "pad at {a:?}: {}",
            app.message
        );
        assert!(peak > 0.);
        assert!((advanced - 256.).abs() < 1e-8);
    };
    press(&mut app);
    pointer(&mut app, &ctx, 1., 1., false);
    assert!(app.library.history().is_empty());
    let returned = |app: &Studio| {
        let state = app.audio.edit(|e| {
            let d = &e.decks[3];
            (d.playing, d.position, d.cue_fraction())
        });
        assert_eq!(state, (false, 16000., 0.));
    };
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
    press(&mut app);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    pointer(&mut app, &ctx, 1., 1., false);
    assert!(app.audio.edit(|e| e.decks[3].playing));
    assert_eq!(app.library.history().len(), 1);
    app.audio.edit(|e| {
        e.decks[3].seek(0.7);
        e.decks[3].set_slip(true);
    });
    let a = locate(&mut app);
    pointer(&mut app, &ctx, a.x, a.y, true);
    let advancing = app.audio.edit(|e| {
        let before = e.decks[3].position;
        e.render(&mut [[0.; 2]; 256], 8000);
        before >= 56000. && e.decks[3].position > before && !e.decks[3].key_lock
    });
    pointer(&mut app, &ctx, 1., 1., false);
    assert!(
        advancing
            && app
                .audio
                .edit(|e| e.decks[3].playing && e.decks[3].position > 56000.)
    );
    app.audio.edit(|e| e.decks[3].set_slip(false));
    let a = locate(&mut app);
    click(&mut app, &ctx, a.x, a.y);
    assert!(
        app.audio
            .edit(|e| e.decks[3].playing && (16000. ..56000.).contains(&e.decks[3].position))
    );
    assert_eq!(app.library.history().len(), 1);
    app.stop_all();
}

#[test]
#[ignore = "requires four local OPEN_PLAY_TEST_TRACKS with compatible grids"]
fn local_slip_pad_keeps_sync_and_direct_launch_releases_only_d() {
    let tracks = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(tracks.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(tracks, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    app.library.edit_row(3).cues[0] = Some(2.);
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            d.seek(0.28 + i as f64 * 0.08);
        }
    });
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    for (x, y) in [
        (101., 391.),
        (897., 391.),
        (101., 579.),
        (897., 579.),
        (1324., 265.),
        (521., 455.),
        (1324., 455.),
    ] {
        click(&mut app, &ctx, x, y);
    }
    assert_group(&app);
    app.pads = Some(3);
    recovery::click_label(&mut app, &ctx, "Slip");
    assert!(app.audio.edit(|e| e.decks[3].slip));
    let a = text_position(&mut app, &ctx, "A\n00:02.0");
    pointer(&mut app, &ctx, a.x, a.y, true);
    assert!(app.audio.edit(|e| e.decks[3].pad_overlay_active()));
    assert_group(&app);
    pointer(&mut app, &ctx, 1., 1., false);
    assert!(!app.audio.edit(|e| e.decks[3].pad_overlay_active()));
    assert_group(&app);
    app.act(3, engine::Deck::toggle);
    let pos = text_position(&mut app, &ctx, "A\n00:02.0");
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.audio.edit(|e| e.decks[3].playing));
    recovery::click_label(&mut app, &ctx, "Play from cue");
    let (master, linked, direct, seconds) = app.audio.edit(|e| {
        let d = &e.decks[3];
        (
            e.master_deck,
            e.decks[1..3].iter().all(|ch| ch.synced && ch.playing),
            d.playing && !d.synced,
            d.position / f64::from(d.track.as_ref().unwrap().rate),
        )
    });
    println!("Direct launch on D at {seconds:.3} s, leader {master:?}, B/C linked {linked}");
    assert!(master == Some(0) && linked && direct && (2. ..3.).contains(&seconds));
    app.stop_all();
}
