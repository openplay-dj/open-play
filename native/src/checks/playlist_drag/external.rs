use super::*;

fn drop_file(app: &mut Studio, ctx: &Context, label: &str, path: &std::path::Path) {
    let pos = text_position(app, ctx, label);
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            events: vec![Event::PointerMoved(pos)],
            dropped_files: vec![egui::DroppedFile {
                path: Some(path.to_owned()),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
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
