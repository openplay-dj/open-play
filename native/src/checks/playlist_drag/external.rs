use super::*;

fn drop_file(app: &mut Studio, ctx: &Context, label: &str, path: &std::path::Path) {
    let pos = text_position(app, ctx, label);
    drop_at(app, ctx, Some(pos), &[path]);
    recovery::settle(app);
}

#[test]
fn file_drop_on_chooser_uses_visible_crate_and_keeps_selection() {
    let root = std::env::temp_dir().join(format!("openplay-chooser-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let state = dir.0.join("library.json");
    let path = dir.0.join("intro.wav");
    let bytes = recovery::fixture_wav();
    fs::write(&path, &bytes).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let current = app.library.create_crate("Opening").unwrap();
    let dest = app.library.create_crate("Closing").unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    hit(&mut app, &ctx, "Opening");
    hit(&mut app, &ctx, "▾");
    frame(&mut app, &ctx, vec![]);
    drop_file(&mut app, &ctx, "Custom", &path);
    assert!(
        app.library.rows.is_empty(),
        "Menu controls must not import files"
    );
    drop_file(&mut app, &ctx, "Closing · 0", &path);
    assert_eq!(
        app.library.crates()[dest].tracks,
        [0],
        "Opening got {:?}",
        app.library.crates()[current].tracks
    );
    assert!(app.library.crates()[current].tracks.is_empty());
    text_position(&mut app, &ctx, "Opening");
    assert!(!app.audible && app.loaded.iter().all(Option::is_none));
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.crates()[dest].tracks, [0]);
    assert!(saved.crates()[current].tracks.is_empty());
    assert!(!saved.rows[0].overview.is_empty());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

fn drop_at(app: &mut Studio, ctx: &Context, pos: Option<Pos2>, paths: &[&std::path::Path]) {
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            events: pos.into_iter().map(Event::PointerMoved).collect(),
            dropped_files: paths
                .iter()
                .map(|p| egui::DroppedFile {
                    path: Some(p.to_path_buf()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
}

#[test]
fn deck_file_drop_loads_only_idle_targets_without_instant_doubles() {
    let root = std::env::temp_dir().join(format!("openplay-deck-file-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let state = dir.0.join("library.json");
    let bytes = recovery::fixture_wav();
    let [first, second, third] = ["first", "second", "third"].map(|name| {
        let file = dir.0.join(format!("{name}.wav"));
        fs::write(&file, &bytes).unwrap();
        file
    });
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.library.instant_doubles = true;
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let [a, b, c, d] = [
        pos2(180., 325.),
        pos2(925., 325.),
        pos2(180., 535.),
        pos2(925., 535.),
    ]
    .map(Some);
    drop_at(&mut app, &ctx, a, &[&first]);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&first), "{}", app.message);
    app.act(0, engine::Deck::toggle);
    drop_at(&mut app, &ctx, b, &[&first]);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&first));
    assert!(
        app.audio
            .edit(|e| e.decks[0].playing && !e.decks[1].playing)
    );
    drop_at(&mut app, &ctx, a, &[&second]);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&first));
    assert!(app.library.index(&second).is_some());
    drop_at(&mut app, &ctx, c, &[&first, &third]);
    recovery::settle(&mut app);
    assert!(app.loaded[2].is_none());
    drop_at(&mut app, &ctx, c, &[&second]);
    recovery::settle(&mut app);
    drop_at(&mut app, &ctx, d, &[&third]);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[2].as_ref(), Some(&second));
    assert_eq!(app.loaded[3].as_ref(), Some(&third));
    assert!(!app.audible);
    assert!(
        app.audio.edit(|e| e.decks.each_ref().map(|d| d.playing)) == [true, false, false, false]
    );
    app.stop_all();
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.rows.len(), 3);
    for file in [first, second, third] {
        assert!(!saved.rows[saved.index(&file).unwrap()].overview.is_empty());
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
}

#[test]
fn deck_file_drop_requires_current_intent_or_explicit_choice() {
    let root = std::env::temp_dir().join(format!("openplay-deck-intent-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let mut app = Studio::new(4, None, false).unwrap();
    let bytes = recovery::fixture_wav();
    let first = dir.0.join("alpha.wav");
    let second = dir.0.join("beta.wav");
    fs::write(&first, &bytes).unwrap();
    fs::write(&second, &bytes).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let d = pos2(925., 535.);
    frame(&mut app, &ctx, vec![Event::PointerMoved(d)]);
    drop_at(&mut app, &ctx, None, &[&first]);
    recovery::settle(&mut app);
    assert!(app.loaded.iter().all(Option::is_none));
    hit(&mut app, &ctx, "→ B");
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&first));
    drop_at(&mut app, &ctx, None, &[&second]);
    recovery::settle(&mut app);
    hit(&mut app, &ctx, "Dismiss");
    assert_eq!(app.dropped_track(), None);
    drop_at(&mut app, &ctx, Some(d), &[&first]);
    app.stop_all();
    recovery::settle(&mut app);
    assert!(app.loaded[3].is_none());
    drop_at(&mut app, &ctx, Some(d), &[&first]);
    app.request(app.library.index(&second).unwrap(), 3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&second));
    drop_at(&mut app, &ctx, Some(d), &[&first]);
    app.set_count(2);
    app.set_count(4);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&second));
    app.press_cue_key(3);
    drop_at(&mut app, &ctx, Some(d), &[&first]);
    app.release_cue_key(3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&second));
    app.drop_files(vec![first.clone()], Some(3), true);
    app.drop_files(vec![second.clone()], Some(3), true);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&second));
    let folder = dir.0.join("Set.wav");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("new.wav"), &bytes).unwrap();
    drop_at(&mut app, &ctx, Some(d), &[&folder]);
    recovery::settle(&mut app);
    assert_eq!(app.library.crates()[0].name, "Set.wav");
    assert_eq!(app.loaded[3].as_ref(), Some(&second));
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));

    app.set_count(2);
    drop_at(&mut app, &ctx, Some(pos2(180., 325.)), &[&second]);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&second));
    assert!(app.audio.edit(|e| !e.decks[0].playing));
}
