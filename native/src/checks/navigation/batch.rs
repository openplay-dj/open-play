use super::*;
use egui::PointerButton;
use std::path::PathBuf;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn press(app: &mut Studio, ctx: &Context, name: &str, button: PointerButton, modifiers: Modifiers) {
    let pos = text_position(app, ctx, name);
    for pressed in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    }
}

#[test]
fn batch_selection_follows_display_order() {
    let dir = std::env::temp_dir().join(format!("openplay-batch-selection-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Scratch(dir);
    let state = dir.0.join("library.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let labels = ["mix-d", "mix-b", "other", "mix-a", "mix-c"];
    let paths = labels.map(|name| dir.0.join(format!("{name}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    app.import(paths.to_vec(), true);
    recovery::settle(&mut app);
    let set = app.library.create_crate("Opening").unwrap();
    app.library.append_tracks(set, vec![0]).unwrap();
    let other = app.library.create_crate("Closing").unwrap();
    app.library.append_tracks(other, vec![3]).unwrap();
    app.mark_dirty();
    let before = app.loaded.clone();
    let epochs = app.deck_epoch;
    app.search = "mix".into();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, name, mods| press(app, &ctx, name, PointerButton::Primary, mods);
    hit(&mut app, "TRACK", Modifiers::NONE);
    hit(&mut app, "mix-a", Modifiers::NONE);
    hit(&mut app, "mix-d", Modifiers::SHIFT);
    hit(&mut app, "mix-b", Modifiers::COMMAND);
    text_position(&mut app, &ctx, "3 selected");
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), [3, 4, 0]);
    playlist_drag::drag(&mut app, &ctx, "mix-d", "Opening");
    assert_eq!(app.library.crates()[set].tracks, [0, 3, 4]);
    press(
        &mut app,
        &ctx,
        "mix-a",
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    recovery::click_label(&mut app, &ctx, "Add selection to crate…");
    recovery::click_label(&mut app, &ctx, "Closing");
    assert_eq!(app.library.crates()[other].tracks, [3, 4, 0]);
    app.library.clear_prepare();
    app.mark_dirty();
    hit(&mut app, "TRACK ↑", Modifiers::NONE);
    playlist_drag::drag(&mut app, &ctx, "mix-c", "Prepare");
    assert_eq!(app.library.prepared(), [0, 4, 3]);
    assert_eq!(app.loaded, before);
    assert_eq!(app.deck_epoch, epochs);
    app.search = "mix-b".into();
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), [0, 4, 3]);
    hit(&mut app, "mix-b", Modifiers::NONE);
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), [0, 4, 3, 1]);
    drop(app);
    let restored = library::Library::open(Some(state)).unwrap();
    assert_eq!(restored.prepared(), [0, 4, 3, 1]);
    assert_eq!(restored.crates()[set].tracks, [0, 3, 4]);
    assert_eq!(restored.crates()[other].tracks, [3, 4, 0]);
    assert!(restored.rows.iter().all(|row| !row.overview.is_empty()));
}

#[test]
#[ignore = "needs four OPEN_PLAY_TEST_TRACKS with compatible detected grids"]
fn muted_batch_during_transition() {
    use crate::recording::Status;
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let dir = std::env::temp_dir().join(format!("openplay-batch-mix-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Scratch(dir);
    let state = dir.0.join("library.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.audio.set_recording_dir(dir.0.clone());
    let drain = |app: &mut Studio| {
        let timeout = Instant::now() + Duration::from_secs(120);
        while app.busy() || app.saving() {
            app.tick();
            assert!(Instant::now() < timeout, "{}", app.message);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.save_error.is_none());
    };
    app.import(paths.clone(), true);
    drain(&mut app);
    assert!(!app.audible && app.loaded.iter().all(Option::is_some));
    for (p, name) in paths.iter().zip(["song-a", "song-b", "song-c", "song-d"]) {
        let row = app.library.index(p).unwrap();
        app.library
            .edit_row(row)
            .tags
            .set_edits([name.into(), String::new(), String::new()]);
    }
    app.mark_dirty();
    let epochs = app.deck_epoch;
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            d.seek(0.28 + i as f64 * 0.08);
        }
        e.crossfade = -1.;
        e.decks[1].eq[0] = -24.;
        e.decks[2].gain = 0.;
    });
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 32., 391.);
    pointer(&mut app, &ctx, 32., 391., true);
    assert!(app.held[0] && app.audio.inspect(|e| e.decks[0].playing));
    pointer(&mut app, &ctx, 32., 391., false);
    assert!(!app.audio.inspect(|e| e.decks[0].playing));
    for label in ["REC", "Start recording"] {
        recovery::click_label(&mut app, &ctx, label);
    }
    click(&mut app, &ctx, 1., 1.);
    for (x, y) in [
        (101., 391.),
        (1324., 265.),
        (897., 391.),
        (101., 579.),
        (521., 455.),
    ] {
        click(&mut app, &ctx, x, y);
    }
    for i in 0..=20 {
        app.audio.edit(|e| {
            e.crossfade = i as f32 / 10. - 1.;
            if i == 10 {
                e.decks[0].eq[0] = -24.;
                e.decks[1].eq[0] = 0.;
            }
        });
        frame(&mut app, &ctx, vec![]);
        std::thread::sleep(Duration::from_millis(55));
    }
    for (name, mods) in [("song-b", Modifiers::NONE), ("song-c", Modifiers::SHIFT)] {
        press(&mut app, &ctx, name, PointerButton::Primary, mods);
    }
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), [1, 2]);
    recovery::click_label(&mut app, &ctx, "Prepare");
    let pos = text_position(&mut app, &ctx, "song-b");
    click(&mut app, &ctx, 1320., pos.y);
    drain(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&paths[1]));
    assert_eq!(epochs[..3], app.deck_epoch[..3]);
    app.audio.inspect(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks[..3].iter().all(|d| d.playing));
        assert!(e.decks[1..3].iter().all(|d| d.synced));
        assert!(!e.decks[3].playing);
    });
    app.stop_all();
    app.audio.stop_recording();
    let timeout = Instant::now() + Duration::from_secs(5);
    loop {
        app.tick();
        match app.audio.record_status() {
            Status::Saved {
                path,
                frames,
                warning: None,
                parts: 1,
            } => {
                assert!(path.starts_with(&dir.0));
                let take = media::decode(path).unwrap();
                assert_eq!(take.samples.len() as u64, frames);
                assert!(frames > 48000 && take.samples.iter().any(|s| s[0].abs() > 0.01));
                println!("Muted mix readback: {frames} frames");
                break;
            }
            Status::Failed(err) => panic!("{err}"),
            _ => {
                assert!(Instant::now() < timeout);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    app.capture_session();
    let loaded = app.loaded.clone();
    drop(app);
    let mut restored = Studio::new(4, Some(state), false).unwrap();
    restored.restore_session();
    drain(&mut restored);
    assert_eq!(loaded, restored.loaded);
    assert!(restored.library.rows.iter().all(|r| !r.overview.is_empty()));
    assert!(
        restored
            .audio
            .inspect(|e| e.decks.iter().all(|d| !d.playing))
    );
}
