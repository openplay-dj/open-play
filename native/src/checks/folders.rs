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
    assert_eq!(saved.rows[0].cues[0], Some(0.));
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

fn text_position(app: &mut Studio, ctx: &Context, text: &str) -> Pos2 {
    frame(app, ctx, vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {text}"))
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
