use super::*;
use recovery::{fixture_wav, settle};
use std::{fs, sync::Arc};

#[test]
fn folder_drop_during_mix_keeps_sources_and_saves_ordered_crates() {
    let dir = std::env::temp_dir().join(format!("openplay-folders-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("state.json");
    let set = dir.join("Set");
    let other = dir.join("Other/Set");
    fs::create_dir_all(set.join("A")).unwrap();
    fs::create_dir_all(&other).unwrap();
    let two = set.join("A/2.WAV");
    let ten = set.join("A/10.wav");
    let third = other.join("3.wav");
    let bytes = fixture_wav();
    for path in [
        &ten,
        &two,
        &third,
        &set.join(".hidden.wav"),
        &set.join("notes.txt"),
    ] {
        fs::write(path, &bytes).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&set, set.join("A/back")).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![two.clone(); 4], true);
    settle(&mut app);
    app.hotcue(0, 0, false);
    // Quantize can place the first mark slightly after the file starts.
    let cue = app.library.rows[0].cues[0].expect("initial cue");
    assert!((0.0..0.01).contains(&cue));
    let sources = app.audio.edit(|e| {
        e.decks.each_mut().map(|d| {
            d.toggle();
            d.track.clone().unwrap()
        })
    });
    let ctx = Context::default();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            events: vec![Event::PointerMoved(pos2(42., 80.))],
            dropped_files: vec![egui::DroppedFile {
                path: Some(set),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    settle(&mut app);
    assert_eq!(app.library.rows.len(), 2, "{}", app.message);
    assert_eq!(app.library.crates()[0].tracks, [0, 1]);
    app.import_folder(other);
    settle(&mut app);
    app.import_drop(
        vec![ten.clone(), third.clone(), third.clone()],
        studio::Destination::Existing(0),
    );
    settle(&mut app);
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 128], 8000);
        for (d, source) in e.decks.iter().zip(&sources) {
            assert!(d.playing && d.position > 0.);
            assert!(Arc::ptr_eq(d.track.as_ref().unwrap(), source));
        }
    });
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.rows.len(), 3);
    for (row, path) in saved.rows.iter().zip([two, ten, third]) {
        assert_eq!(row.path, path);
        assert!(!row.overview.is_empty());
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(saved.rows[0].cues[0], Some(cue));
    assert_eq!(saved.crates().len(), 2);
    assert_eq!(saved.crates()[0].name, "Set");
    assert_eq!(saved.crates()[0].tracks, [0, 1, 2]);
    assert_eq!(saved.crates()[1].name, "Set (2)");
    assert_eq!(saved.crates()[1].tracks, [2]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn quitting_after_scan_finishes_the_accepted_crate() {
    let dir = std::env::temp_dir().join(format!("openplay-scan-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("state.json");
    for i in 0..160 {
        fs::write(dir.join(format!("{i}.wav")), []).unwrap();
    }
    let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
    app.preparation_paused = true;
    app.import_folder(dir.clone());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app.registering() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.library.rows.len() <= 128);
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.crates()[0].tracks, (0..160).collect::<Vec<_>>());
    assert_eq!(saved.rows[2].path, dir.join("2.wav"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn drag_library_title_to_d_but_never_replace_playing_a() {
    let dir = std::env::temp_dir().join(format!("openplay-drag-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let first = dir.join("first.wav");
    let second = dir.join("second.wav");
    let bytes = fixture_wav();
    fs::write(&first, &bytes).unwrap();
    fs::write(&second, &bytes).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![first.clone()], true);
    app.import(vec![second.clone()], false);
    settle(&mut app);
    app.act(0, engine::Deck::toggle);
    let ctx = Context::default();
    drag_title(&mut app, &ctx, "second", pos2(180., 325.));
    assert_eq!(app.loaded[0], Some(first));
    assert!(app.message.contains("pause"), "{}", app.message);
    drag_title(&mut app, &ctx, "second", pos2(925., 535.));
    assert_eq!(app.loaded[3], Some(second), "{}", app.message);
    assert!(
        app.audio
            .edit(|e| e.decks[0].playing && !e.decks[3].playing)
    );
    fs::remove_dir_all(dir).unwrap();
}

fn drag_title(app: &mut Studio, ctx: &Context, title: &str, to: Pos2) {
    let from = text_position(app, ctx, title);
    pointer(app, ctx, from.x, from.y, true);
    frame(app, ctx, vec![Event::PointerMoved(from + vec2(12., 0.))]);
    frame(app, ctx, vec![Event::PointerMoved(to)]);
    pointer(app, ctx, to.x, to.y, false);
    settle(app);
}

#[test]
fn drag_library_title_to_crate_appends_once_and_saves_order() {
    let state =
        std::env::temp_dir().join(format!("openplay-crate-drop-{}.json", std::process::id()));
    assert!(!state.exists());
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let first = app.library.add("first.wav".into());
    let second = app.library.add("second.wav".into());
    let target = app.library.create_crate("Warm up").unwrap();
    app.library.append_tracks(target, vec![second]).unwrap();
    let ctx = Context::default();
    let to = text_position(&mut app, &ctx, "Warm up");
    drag_title(&mut app, &ctx, "first", to);
    assert_eq!(app.library.crates()[target].tracks, [second, first]);
    let generation = app.generation;
    drag_title(&mut app, &ctx, "first", to);
    assert_eq!(app.message, "Already in Warm up");
    assert_eq!(app.generation, generation);
    drop(app);
    let saved = library::Library::open(Some(state.clone())).unwrap();
    assert_eq!(saved.crates()[target].tracks, [second, first]);
    fs::remove_file(state).unwrap();
}

#[test]
fn same_track_library_double_prefers_pair_but_restore_keeps_independent_positions() {
    let root = std::env::temp_dir().join(format!("openplay-library-double-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let first = root.join("first.wav");
    let other = root.join("other.wav");
    let state = root.join("library.json");
    for p in [&first, &other] {
        fs::write(p, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![first.clone(), other.clone(), first.clone()], true);
    settle(&mut app);
    assert!(!app.library.instant_doubles);
    app.audio.edit(|e| {
        e.decks[0].seek(0.1);
        e.decks[2].seek(0.5);
        e.decks[2].quantize = false;
        e.decks[3].quantize = false;
        e.decks[2].loop_in().unwrap();
        e.decks[2].seek(0.6);
    });
    let ctx = Context::default();
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "Instant Doubles");
    assert!(app.library.instant_doubles);
    click(&mut app, &ctx, 2., 2.);
    // The source is still buffered even though the original volume disappeared.
    let moved = root.join("unmounted.wav");
    fs::rename(&first, &moved).unwrap();
    drag_title(&mut app, &ctx, "first", pos2(925., 535.));
    assert_eq!(app.loaded[3], Some(first.clone()), "{}", app.message);
    let linked = app.audio.edit(|e| {
        let c = &e.decks[2];
        let d = &e.decks[3];
        d.muted
            && d.position == 48000.
            && std::sync::Arc::ptr_eq(c.track.as_ref().unwrap(), d.track.as_ref().unwrap())
    });
    assert!(linked);
    app.pads = Some(3);
    recovery::click_label(&mut app, &ctx, "Out");
    let loops = app.audio.edit(|e| {
        let c = &e.decks[2];
        let d = &e.decks[3];
        (c.pending_loop_in(), c.loop_range(), d.loop_range())
    });
    app.pads = None;
    // C's paired deck D has the wrong row. Prefer a matching source over any other track.
    app.load_from_library(1, 2);
    assert_eq!(app.loaded[2], Some(other.clone()));
    app.audio.edit(|e| e.decks[3].seek(0.7));
    fs::rename(moved, &first).unwrap();
    drop(app);
    let mut app = Studio::new(2, Some(state), false).unwrap();
    assert!(app.library.instant_doubles);
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.count, 4);
    let states = app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| (d.playing, d.position.round() as u64))
    });
    assert_eq!(
        states,
        [(false, 8000), (false, 0), (false, 0), (false, 56000)]
    );
    drop(app);
    fs::remove_dir_all(root).unwrap();
    assert_eq!(loops, (Some(40000.), None, Some((40000., 48000.))));
}

#[test]
fn reveal_containing_crate_keeps_filtered_track_in_view() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    app.search = "night".into();
    for i in 0..50 {
        app.library.add(format!("night-{i}.wav").into());
    }
    app.library.create_crate("Other").unwrap();
    let set = app.library.create_crate("Closing").unwrap();
    app.library
        .append_tracks(set, (0..50).rev().collect())
        .unwrap();
    let from = text_position(&mut app, &ctx, "night-0");
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(from),
                Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    frame(&mut app, &ctx, vec![]);
    let menu = text_position(&mut app, &ctx, "Closing");
    click(&mut app, &ctx, menu.x, menu.y);
    frame(&mut app, &ctx, vec![]);
    let visible = text_position(&mut app, &ctx, "night-0");
    assert!(visible.y > from.y && visible.y < 900.);
    text_position(&mut app, &ctx, "Remove");
    assert_eq!(app.search, "night");
    assert_eq!(app.library.crates()[set].tracks[0], 49);
    assert!(app.loaded.iter().all(Option::is_none));
}
