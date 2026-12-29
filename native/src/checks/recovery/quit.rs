use super::*;
use egui::{ViewportCommand, ViewportEvent, ViewportId};

#[test]
fn offline_layout_survives_reconnect() {
    let dir = std::env::temp_dir().join(format!("openplay-offline-layout-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let drive = dir.join("drive");
    let missing = dir.join("unmounted");
    fs::create_dir(&drive).unwrap();
    let tracks = (0..4)
        .map(|d| drive.join(format!("{d}.wav")))
        .collect::<Vec<_>>();
    for file in &tracks {
        fs::write(file, fixture_wav()).unwrap();
    }
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        app.import(tracks.clone(), true);
        settle(&mut app);
        app.audio.edit(|e| {
            for (i, d) in e.decks.iter_mut().enumerate() {
                d.seek((i + 1) as f64 / 10.);
            }
        });
        app.set_count(2);
    }
    fs::rename(&drive, &missing).unwrap();
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        app.restore_session();
        settle(&mut app);
        assert_eq!(app.count, 2);
        app.set_count(4);
        for d in 0..4 {
            assert_eq!(app.missing_assignment(d), Some(d));
        }
    }
    fs::rename(&missing, &drive).unwrap();
    // An untouched launch should not overwrite the previous layout.
    drop(Studio::new(2, Some(state.clone()), false).unwrap());
    let mut app = Studio::new(2, Some(state), false).unwrap();
    app.restore_session();
    settle(&mut app);
    let count = app.count;
    assert_eq!(
        app.loaded.to_vec(),
        tracks.into_iter().map(Some).collect::<Vec<_>>()
    );
    let positions = app
        .audio
        .inspect(|e| e.decks.each_ref().map(|d| (d.position, d.playing)));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        positions,
        [8000., 16000., 24000., 32000.].map(|p| (p, false))
    );
    assert_eq!(count, 4);
}

fn close(app: &mut Studio, ctx: &Context) -> bool {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let out = ctx.run(input, |ctx| app.draw(ctx));
    out.viewport_output[&ViewportId::ROOT]
        .commands
        .contains(&ViewportCommand::CancelClose)
}

#[test]
fn failed_save_on_close_keeps_edits_for_retry() {
    let dir = std::env::temp_dir().join(format!("openplay-failed-close-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    fs::create_dir(&state).unwrap();
    app.library.create_crate("New set").unwrap();
    app.mark_dirty();
    app.save();
    app.library.rename_crate(0, "Revised").unwrap();
    app.mark_dirty();
    let cancelled = close(&mut app, &ctx);
    settle_writer(&mut app);
    assert!(app.save_error.is_some());
    fs::remove_dir(&state).unwrap();
    if cancelled {
        click_label(&mut app, &ctx, "Retry and quit");
        settle_writer(&mut app);
        assert!(app.save_error.is_none());
        assert!(
            frame(&mut app, &ctx, vec![]).viewport_output[&ViewportId::ROOT]
                .commands
                .contains(&ViewportCommand::Close)
        );
        assert!(!close(&mut app, &ctx));
        let saved = library::Library::open(Some(state)).unwrap();
        assert_eq!(saved.crates()[0].name, "Revised");
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
    assert!(cancelled, "failed save must cancel the close request");
}

#[test]
fn keep_open_then_discard_leaves_the_last_saved_library() {
    let dir = std::env::temp_dir().join(format!("openplay-discard-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let prior = dir.join("prior.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let ctx = Context::default();
    app.library.create_crate("Original").unwrap();
    app.mark_dirty();
    settle_writer(&mut app);
    let bytes = fs::read(&state).unwrap();
    fs::rename(&state, &prior).unwrap();
    fs::create_dir(&state).unwrap();
    app.library.rename_crate(0, "Pending").unwrap();
    app.mark_dirty();
    settle_writer(&mut app);
    assert!(close(&mut app, &ctx));
    click_label(&mut app, &ctx, "Keep open");
    assert!(app.quit == studio::Quit::Open);
    assert_eq!(app.library.crates()[0].name, "Pending");
    assert!(close(&mut app, &ctx));
    fs::remove_dir(&state).unwrap();
    fs::rename(&prior, &state).unwrap();
    click_label(&mut app, &ctx, "Quit without saving");
    assert!(!close(&mut app, &ctx));
    drop(app);
    let after = fs::read(state).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(bytes, after);
}

#[test]
fn interrupted_four_deck_checkpoint() {
    const CHILD: &str = "OPEN_PLAY_ISOLATED_CHECKPOINT_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        let dir = std::path::PathBuf::from(root);
        let mut app = Studio::new(4, Some(dir.join("session.json")), false).unwrap();
        app.import((0..4).map(|d| dir.join(format!("{d}.wav"))).collect(), true);
        settle(&mut app);
        app.change_grid(
            3,
            studio::timing::Timing {
                fixed: Some(120.),
                ..Default::default()
            },
        );
        app.jump(3, 4);
        app.hotcue(3, 0, false);
        app.library
            .crate_from_folder("Set", vec![3, 0, 2, 1])
            .unwrap();
        app.mark_dirty();
        app.audio.edit(|e| {
            for (i, d) in e.decks.iter_mut().enumerate() {
                d.seek((i + 1) as f64 / 10.);
                d.toggle();
            }
            e.render(&mut [[0.; 2]; 800], 8000);
            assert!(e.decks.iter().all(|d| d.playing));
        });
        // The first settled tick checkpoints the mix. Skip Studio::drop entirely.
        app.tick();
        settle_writer(&mut app);
        assert!(app.save_error.is_none());
        std::process::exit(73);
    }
    let dir = std::env::temp_dir().join(format!("openplay-interrupted-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for d in 0..4 {
        fs::write(dir.join(format!("{d}.wav")), fixture_wav()).unwrap();
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "checks::recovery::quit::interrupted_four_deck_checkpoint",
            "--nocapture",
        ])
        .env(CHILD, &dir)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    let mut restored = Studio::new(2, Some(dir.join("session.json")), false).unwrap();
    assert!(restored.loaded.iter().all(Option::is_none));
    restored.restore_session();
    settle(&mut restored);
    let positions = restored
        .audio
        .inspect(|e| e.decks.each_ref().map(|d| (d.position, d.playing)));
    let order = restored.library.crates()[0].tracks.clone();
    let row = restored.library.rows[3].clone();
    drop(restored);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(order, [3, 0, 2, 1]);
    assert_eq!(row.cues[0], Some(2.));
    assert_eq!(row.timing.fixed, Some(120.));
    assert_eq!(
        positions,
        [8800., 16800., 24800., 32800.].map(|p| (p, false))
    );
}
