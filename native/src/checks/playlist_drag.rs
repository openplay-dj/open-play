mod external;
use super::*;
use std::{fs, path::PathBuf};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hit(app: &mut Studio, ctx: &Context, name: &str) {
    let p = text_position(app, ctx, name);
    click(app, ctx, p.x, p.y);
}

pub(super) fn drag(app: &mut Studio, ctx: &Context, name: &str, target: &str) {
    // A changed crate tree may move the popup above the toolbar.
    frame(app, ctx, vec![]);
    frame(app, ctx, vec![]);
    let from = text_position(app, ctx, name);
    let to = text_position(app, ctx, target);
    pointer(app, ctx, from.x, from.y, true);
    frame(app, ctx, vec![Event::PointerMoved(from + vec2(12., 0.))]);
    frame(app, ctx, vec![Event::PointerMoved(to)]);
    pointer(app, ctx, to.x, to.y, false);
}

#[test]
fn playlist_drag_nests_checks_cycles_and_returns_to_root() {
    let dir = std::env::temp_dir().join(format!("openplay-nest-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Scratch(dir);
    let path = dir.0.join("library.json");
    let mut app = Studio::new(4, Some(path.clone()), false).unwrap();
    let p = app.library.create_crate("Set").unwrap();
    let c = app.library.create_crate("Opening").unwrap();
    let row = app.library.add("loop.wav".into());
    app.library.toggle_member(c, row).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    hit(&mut app, &ctx, "▾");
    drag(&mut app, &ctx, "Opening · 1", "Set · 0");
    assert_eq!(app.library.crates()[c].parent, Some(p));
    assert_eq!(app.library.crate_members(p).unwrap(), [row]);
    app.save();
    settle_writer(&mut app);
    assert_eq!(
        library::Library::open(Some(path.clone())).unwrap().crates()[c].parent,
        Some(p)
    );
    drag(&mut app, &ctx, "Set · 0", "Opening · 1");
    assert_eq!(app.library.crates()[p].parent, None);
    assert!(app.message.contains("itself"), "{}", app.message);
    drag(&mut app, &ctx, "Opening · 1", "Drop here for top level");
    assert_eq!(app.library.crates()[c].parent, None);
    assert!(app.library.crate_members(p).unwrap().is_empty());
    assert_eq!(app.library.crates()[c].tracks, [row]);
    drop(app);
    let saved = library::Library::open(Some(path)).unwrap();
    assert_eq!(saved.crates()[c].parent, None);
    assert_eq!(saved.crates()[c].tracks, [row]);
}

#[test]
fn playlist_drag_orders_and_prepares_while_filtered_then_reopens() {
    let dir = std::env::temp_dir().join(format!("openplay-order-drag-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Scratch(dir);
    let state = dir.0.join("state.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let bytes = recovery::fixture_wav();
    let labels = ["mix-one", "other", "mix-three", "mix-four"];
    let originals = std::env::var_os("OPEN_PLAY_TEST_TRACKS");
    let paths: [PathBuf; 4] = if let Some(paths) = &originals {
        std::env::split_paths(paths)
            .take(4)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    } else {
        labels.map(|s| {
            let p = dir.0.join(format!("{s}.wav"));
            fs::write(&p, &bytes).unwrap();
            p
        })
    };
    app.import(paths.to_vec(), true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.loaded.iter().all(Option::is_some));
    // Give local files short, repeatable display names in the disposable library.
    for (p, name) in paths.iter().zip(labels) {
        let id = app.library.index(p).unwrap();
        app.library
            .edit_row(id)
            .tags
            .set_edits([name.into(), String::new(), String::new()]);
    }
    let before = app.loaded.clone();
    app.act(0, engine::Deck::toggle);
    let set = app.library.create_crate("Set").unwrap();
    let ids = paths.each_ref().map(|p| app.library.index(p).unwrap());
    app.library.append_tracks(set, ids.to_vec()).unwrap();
    app.mark_dirty();
    let ctx = Context::default();
    view::style(&ctx);
    hit(&mut app, &ctx, "Set");
    app.search = "mix".into();
    for _ in 0..2 {
        drag(&mut app, &ctx, "mix-four", "Prepare");
    }
    assert_eq!(app.library.prepared(), [ids[3]]);
    hit(&mut app, &ctx, "Order");
    drag(&mut app, &ctx, "4. mix-four", "1. mix-one");
    let expected = [ids[3], ids[0], ids[1], ids[2]];
    assert_eq!(app.library.crates()[set].tracks, expected);
    assert_eq!(app.search, "mix");
    assert!(!app.audible);
    assert_eq!(before, app.loaded);
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 256], 48000);
        assert!(e.decks[0].playing && e.decks[0].position > 0.);
    });
    app.stop_all();
    drop(app);
    let reopened = library::Library::open(Some(state)).unwrap();
    assert_eq!(reopened.crates()[set].tracks, expected);
    assert_eq!(reopened.prepared(), [ids[3]]);
    for (i, p) in ids.into_iter().zip(paths) {
        let row = &reopened.rows[i];
        assert_eq!(row.path, p);
        assert!(!row.overview.is_empty());
        if originals.is_none() {
            assert_eq!(fs::read(p).unwrap(), bytes);
        }
    }
}

#[test]
fn crate_mixed_drop_exports_and_reopens_in_encounter_order() {
    let root = std::env::temp_dir().join(format!("openplay-mixed-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let state = dir.0.join("library.json");
    let folder = dir.0.join("set");
    fs::create_dir(&folder).unwrap();
    let playlist = dir.0.join("external.m3u8");
    let out = dir.0.join("result.m3u8");
    let expected = [
        "seed.wav",
        "intro.wav",
        "lost.wav",
        "bridge.wav",
        "set/2.wav",
        "set/10.wav",
        "outro.wav",
    ]
    .map(|p| dir.0.join(p));
    let bytes = recovery::fixture_wav();
    for (i, p) in expected.iter().enumerate() {
        if i != 2 {
            fs::write(p, &bytes).unwrap();
        }
    }
    fs::write(
        &playlist,
        "#EXTM3U\nlost.wav\nintro.wav\nbridge.wav\nseed.wav\n",
    )
    .unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![expected[0].clone(); 4], true);
    recovery::settle(&mut app);
    let set = app.library.create_crate("Mix").unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let drop_paths = |app: &mut Studio, pos: Pos2, paths: Vec<PathBuf>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
                events: vec![Event::PointerMoved(pos)],
                dropped_files: paths
                    .into_iter()
                    .map(|path| egui::DroppedFile {
                        path: Some(path),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        recovery::settle(app);
    };
    let name = text_position(&mut app, &ctx, "Mix");
    drop_paths(&mut app, name, vec![expected[0].clone()]);
    assert_eq!(app.library.crates()[set].tracks, [0]);
    hit(&mut app, &ctx, "Mix");
    let title = text_position(&mut app, &ctx, "seed");
    app.act(0, engine::Deck::toggle);
    drop_paths(
        &mut app,
        title,
        vec![
            expected[1].clone(),
            playlist,
            folder,
            expected[6].clone(),
            expected[4].clone(),
        ],
    );
    assert_eq!(app.library.crates().len(), 1);
    assert_eq!(app.library.crates()[set].tracks, [0, 1, 2, 3, 4, 5, 6]);
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&expected[0])));
    assert!(!app.audible && app.audio.edit(|e| e.decks[0].playing));
    app.export_playlist(set, out.clone()).unwrap();
    recovery::settle(&mut app);
    assert_eq!(library::playlist::read(&out).unwrap(), expected);
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.crates()[set].tracks, [0, 1, 2, 3, 4, 5, 6]);
    for (i, path) in expected.iter().enumerate() {
        assert_eq!(&saved.rows[i].path, path);
        if i != 2 {
            assert_eq!(fs::read(path).unwrap(), bytes);
            assert!(!saved.rows[i].overview.is_empty());
        }
    }
}

#[test]
fn crate_copy_from_open_set_by_menu_and_drag_keeps_current_selection() {
    let root = std::env::temp_dir().join(format!("openplay-add-crate-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let state = dir.0.join("library.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let track = app.library.add(dir.0.join("night.wav"));
    for name in ["Source", "Warmup", "Encore"] {
        app.library.create_crate(name).unwrap();
    }
    for i in 0..10 {
        app.library.create_crate(&format!("Other {i}")).unwrap();
    }
    app.library.toggle_member(0, track).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    hit(&mut app, &ctx, "Source");
    app.search = "night".into();
    let from = text_position(&mut app, &ctx, "night");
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
    recovery::click_label(&mut app, &ctx, "Add to crate…");
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("warm".into())]);
    recovery::click_label(&mut app, &ctx, "Warmup");
    assert_eq!(app.library.crates()[1].tracks, [track]);
    let arrow = text_position(&mut app, &ctx, "▾");
    let from = text_position(&mut app, &ctx, "night");
    pointer(&mut app, &ctx, from.x, from.y, true);
    for at in [from + vec2(12., 0.), arrow, arrow] {
        frame(&mut app, &ctx, vec![Event::PointerMoved(at)]);
    }
    let to = text_position(&mut app, &ctx, "Encore");
    // The tall chooser opens over the bottom right deck. It owns this release.
    assert!(
        to.x > 792. && to.y < arrow.y - 60.,
        "{to:?}, arrow {arrow:?}"
    );
    frame(&mut app, &ctx, vec![Event::PointerMoved(to)]);
    pointer(&mut app, &ctx, to.x, to.y, false);
    assert!(app.pending.iter().all(Option::is_none));
    assert_eq!(app.library.crates()[2].tracks, [track]);
    assert_eq!(app.search, "night");
    text_position(&mut app, &ctx, "Source");
    text_position(&mut app, &ctx, "Remove");
    assert!(app.loaded.iter().all(Option::is_none));
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert!(saved.crates()[..3].iter().all(|c| c.tracks == [track]));
    assert_eq!(saved.rows.len(), 1);
}
