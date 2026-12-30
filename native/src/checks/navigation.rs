use super::*;
use egui::{Key, Modifiers};
use std::fs;

fn key(app: &mut Studio, ctx: &Context, key: Key, modifiers: Modifiers) {
    let events = [true, false].map(|pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    });
    frame(app, ctx, events.into());
}

#[test]
fn filtered_library_keys_follow_order_and_protect_playback() {
    let dir = std::env::temp_dir().join(format!("openplay-library-keys-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let paths = ["mix-zulu", "skip", "mix-alpha"].map(|s| dir.join(format!("{s}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths.to_vec(), false);
    recovery::settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    app.search = "mix".into();
    let hit = |app: &mut Studio, name| {
        let p = text_position(app, &ctx, name);
        click(app, &ctx, p.x, p.y);
    };
    hit(&mut app, "TRACK");
    hit(&mut app, "mix-alpha");
    key(&mut app, &ctx, Key::ArrowDown, Modifiers::NONE);
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(
        app.library.prepared(),
        &[app.library.index(&paths[0]).unwrap()]
    );
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    app.act(1, engine::Deck::toggle);
    key(&mut app, &ctx, Key::ArrowUp, Modifiers::NONE);
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    assert!(app.message.contains("Pause"));
    key(
        &mut app,
        &ctx,
        Key::ArrowLeft,
        Modifiers::SHIFT | Modifiers::ALT,
    );
    assert!(app.pending[0].is_none());
    key(&mut app, &ctx, Key::ArrowLeft, Modifiers::SHIFT);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&paths[2]));
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    assert!(app.audio.edit(|e| e.decks[1].playing));
    app.stop_all();
    app.search = "skip".into();
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    assert!(app.pending[1].is_none());
    app.search = "no matching results".into();
    key(
        &mut app,
        &ctx,
        Key::F,
        Modifiers::COMMAND | Modifiers::SHIFT,
    );
    assert!(!ctx.wants_keyboard_input());
    key(&mut app, &ctx, Key::F, Modifiers::COMMAND);
    assert!(ctx.wants_keyboard_input());
    key(&mut app, &ctx, Key::W, Modifiers::NONE);
    frame(&mut app, &ctx, vec![Event::Text("w".into())]);
    assert!(app.search.contains('w'));
    assert!(app.audio.edit(|e| !e.decks[0].playing));
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    assert!(app.pending[1].is_none());
    assert!(!app.audible);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keyboard_history_tracks_repeated_entries_by_slot() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let a = app.library.add("first.wav".into());
    let b = app.library.add("repeat.wav".into());
    for id in [a, b, b] {
        assert!(app.library.record_play(id, 0, true));
    }
    let p = text_position(&mut app, &ctx, "History");
    click(&mut app, &ctx, p.x, p.y);
    for _ in 0..3 {
        key(&mut app, &ctx, Key::ArrowDown, Modifiers::NONE);
    }
    key(&mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), [a]);
}

#[test]
fn crate_switch_clears_search_before_keyboard_load_and_preserves_order() {
    let dir = std::env::temp_dir().join(format!("openplay-crate-keys-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let paths = ["zulu", "skip", "alpha"].map(|s| dir.join(format!("{s}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths.to_vec(), false);
    recovery::settle(&mut app);
    let [zulu, skip, alpha] = paths.each_ref().map(|p| app.library.index(p).unwrap());
    let preview = app.library.rows[zulu].overview.clone();
    assert!(!preview.is_empty());
    let first = app.library.create_crate("Opening").unwrap();
    let next = app.library.create_crate("Closing").unwrap();
    app.library.append_tracks(first, vec![skip, alpha]).unwrap();
    app.library.append_tracks(next, vec![zulu, alpha]).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, name| recovery::click_label(app, &ctx, name);
    let y = |app: &mut Studio, name| text_position(app, &ctx, name).y;
    hit(&mut app, "TRACK");
    assert!(y(&mut app, "alpha") < y(&mut app, "zulu"));
    hit(&mut app, "Opening");
    hit(&mut app, "TRACK");
    app.search = "skip".into();
    hit(&mut app, "skip");
    hit(&mut app, "▾");
    hit(&mut app, "Closing · 2");
    assert!(app.search.is_empty(), "previous filter hid the new crate");
    let top = y(&mut app, "zulu");
    assert!(top < y(&mut app, "alpha"));
    assert!(frame(&mut app, &ctx, vec![]).shapes.iter().any(|s| {
        s.clip_rect.size() == vec2(190., 24.)
            && s.clip_rect.contains(pos2(105., top))
            && matches!(&s.shape, egui::Shape::Mesh(mesh) if !mesh.vertices.is_empty())
    }));
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    assert!(app.pending[1].is_none() && app.loaded[1].is_none());
    key(&mut app, &ctx, Key::ArrowDown, Modifiers::NONE);
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    app.search = "zulu".into();
    hit(&mut app, "All tracks");
    assert!(app.search.is_empty());
    assert!(y(&mut app, "alpha") < y(&mut app, "zulu"));
    assert_eq!(app.library.crates()[next].tracks, [zulu, alpha]);
    assert_eq!(app.library.rows[zulu].overview, preview);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn restored_selection_only_loads_while_visible() {
    let dir = std::env::temp_dir().join(format!("openplay-selection-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let paths = ["other", "chosen"].map(|name| dir.join(format!("{name}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let open = || {
        let app = Studio::new(4, Some(state.clone()), false).unwrap();
        assert!(!app.audible && !app.cue_output);
        let ctx = Context::default();
        view::style(&ctx);
        (app, ctx)
    };
    let highlighted = |app: &mut Studio, ctx: &Context| {
        let y = text_position(app, ctx, "chosen").y;
        frame(app, ctx, vec![]).shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Rect(r)
                if r.rect.width() == 3. && r.rect.height() == 26. && r.rect.y_range().contains(y))
        })
    };
    {
        let (mut app, ctx) = open();
        app.import(paths.to_vec(), false);
        recovery::settle(&mut app);
        recovery::click_label(&mut app, &ctx, "chosen");
        assert!(highlighted(&mut app, &ctx));
        assert!(app.loaded.iter().all(Option::is_none));
    }

    let (mut app, ctx) = open();
    assert!(highlighted(&mut app, &ctx), "selection was lost on reopen");
    app.search = "other".into();
    text_position(&mut app, &ctx, "other");
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    assert!(app.pending.iter().all(Option::is_none));
    recovery::settle(&mut app);
    assert!(app.loaded.iter().all(Option::is_none));

    app.search.clear();
    assert!(highlighted(&mut app, &ctx));
    key(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[1]));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
mod batch;
