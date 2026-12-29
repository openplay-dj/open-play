use super::*;
use recovery::{fixture_wav, settle};
use std::fs;

#[test]
fn retry_missing_preview_while_bulk_preparation_is_paused() {
    let dir = std::env::temp_dir().join(format!("openplay-preview-retry-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let [playing, missing, waiting] =
        ["playing", "returning", "waiting"].map(|name| dir.join(format!("{name}.wav")));
    let bytes = fixture_wav();
    fs::write(&playing, &bytes).unwrap();
    fs::write(&waiting, &bytes).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![playing; 4], true);
    settle(&mut app);
    app.act(0, engine::Deck::toggle);
    let loaded = app.loaded.clone();
    assert!(loaded.iter().all(Option::is_some));
    app.import(vec![missing.clone()], false);
    settle(&mut app);
    assert!(app.failed.contains(&1));
    assert!(app.library.rows[1].overview.is_empty());

    app.import(vec![waiting], false);
    app.preparation_paused = true;
    app.search = "returning".into();
    let ctx = Context::default();
    view::style(&ctx);
    let y = text_position(&mut app, &ctx, "returning").y;
    let preview = pos2(105., y);
    let visible = |out: egui::FullOutput| {
        out.shapes.iter().any(|s| {
            s.clip_rect.size() == vec2(190., 24.)
                && s.clip_rect.contains(preview)
                && matches!(&s.shape, egui::Shape::Mesh(mesh) if !mesh.vertices.is_empty())
        })
    };
    assert!(!visible(frame(&mut app, &ctx, vec![])));
    fs::write(&missing, &bytes).unwrap();
    click(&mut app, &ctx, preview.x, preview.y);
    settle(&mut app);
    assert!(!app.failed.contains(&1), "{}", app.message);
    assert!(!app.library.rows[1].overview.is_empty());
    assert!(visible(frame(&mut app, &ctx, vec![])));
    assert!(app.preparation_paused && app.library.rows[2].overview.is_empty());
    assert_eq!(app.queued(), 1);
    assert_eq!(app.loaded, loaded);
    assert!(app.audio.edit(|e| e.decks[0].playing));
    assert_eq!(fs::read(missing).unwrap(), bytes);

    // Search must move the visible track ahead of the older hidden one when
    // the queue resumes. Pause immediately after dispatching one decoder.
    let later = dir.join("later.wav");
    fs::write(&later, &bytes).unwrap();
    app.import(vec![later], false);
    app.search = "later".into();
    let y = text_position(&mut app, &ctx, "later").y;
    app.preparation_paused = false;
    app.tick();
    app.preparation_paused = true;
    settle(&mut app);
    assert!(!app.library.rows[3].overview.is_empty());
    assert!(app.library.rows[2].overview.is_empty());
    assert!(visible(frame(&mut app, &ctx, vec![])));

    app.search = "waiting".into();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 105., y);
    settle(&mut app);
    assert!(!app.library.rows[2].overview.is_empty());
    assert_eq!(app.loaded, loaded);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ready_preview_selects_and_loads_only_the_same_row_and_deck() {
    let dir = std::env::temp_dir().join(format!("openplay-wave-cell-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("prefs.json");
    let paths = ["first", "second"].map(|s| dir.join(format!("{s}.wav")));
    for path in &paths {
        fs::write(path, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(paths.to_vec(), false);
    settle(&mut app);
    app.active_deck = Some(3);
    let ctx = Context::default();
    view::style(&ctx);
    let first = text_position(&mut app, &ctx, "first");
    let second = text_position(&mut app, &ctx, "second");
    click(&mut app, &ctx, 105., first.y);
    click(&mut app, &ctx, 105., second.y);
    assert!(app.pending.iter().all(Option::is_none));
    assert!(app.loaded.iter().all(Option::is_none));
    let event = Event::Key {
        key: egui::Key::P,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(&mut app, &ctx, vec![event]);
    assert_eq!(app.library.prepared(), &[1]);

    let ctx = Context::default();
    view::style(&ctx);
    let y = text_position(&mut app, &ctx, "first").y;
    click(&mut app, &ctx, 105., y);
    click(&mut app, &ctx, 105., y);
    settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&paths[0]));
    assert!(app.loaded[..3].iter().all(Option::is_none));
    app.act(3, engine::Deck::toggle);
    let ctx = Context::default();
    view::style(&ctx);
    let y = text_position(&mut app, &ctx, "second").y;
    click(&mut app, &ctx, 105., y);
    click(&mut app, &ctx, 105., y);
    assert!(app.message.contains("Pause"), "{}", app.message);
    assert!(app.audio.edit(|e| e.decks[3].playing));
    app.stop_all();
    let columns = |app: &mut Studio, choice| {
        for name in ["Library ▾", "Columns…", choice, "Done"] {
            recovery::click_label(app, &ctx, name);
        }
    };
    columns(&mut app, "Preview waveform");
    assert!(app.library.hide_library_waves);
    assert!(text_position(&mut app, &ctx, "first").x < 100.);
    recovery::click_label(&mut app, &ctx, "TRACK");
    recovery::click_label(&mut app, &ctx, "Reset sort");
    assert!(text_position(&mut app, &ctx, "TRACK").x < 100.);
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    assert!(app.library.hide_library_waves);
    assert!(!app.library.rows[0].overview.is_empty());
    columns(&mut app, "Restore defaults");
    assert!(!app.library.hide_library_waves);
    assert_eq!(text_position(&mut app, &ctx, "first"), first);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
