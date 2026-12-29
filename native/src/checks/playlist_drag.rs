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

fn drag(app: &mut Studio, ctx: &Context, name: &str, target: &str) {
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
    app.search = "mix".into();
    let ctx = Context::default();
    view::style(&ctx);
    hit(&mut app, &ctx, "Set");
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
