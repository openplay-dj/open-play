use super::*;
use std::fs;

#[test]
fn held_queue_keeps_explicit_deck_loads_available() {
    let dir = std::env::temp_dir().join(format!("openplay-queue-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    // Even if one decode finishes per input frame, several jobs remain at release.
    let paths = [0, 1, 2, 3, 4, 5].map(|s| dir.join(format!("{s}.wav")));
    for path in &paths {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    app.import(paths.iter().cycle().take(12).cloned().collect(), false);
    app.preparation_paused = true;
    while app.registering() {
        app.tick();
    }
    app.preparation_paused = false;
    assert_eq!(app.queued(), 6);
    let y = 46. + 854. * (0.235 + 0.44) + 3. + 36. + 3. + 23.;
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 132., y);
    assert!(app.preparation_paused);
    app.request(5, 2);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[2].as_ref(), Some(&paths[5]));
    assert!(app.library.rows[4].overview.is_empty());
    app.act(2, engine::Deck::toggle);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 132., y);
    recovery::settle(&mut app);
    assert_eq!(app.queued(), 0);
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    assert!(app.audio.edit(|e| e.decks[2].playing));
    drop(app);
    for path in paths {
        fs::remove_file(path).unwrap()
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn large_import_deduplicates_without_touching_files() {
    let mut app = Studio::new(4, None, false).unwrap();
    let paths = (0..10000)
        .map(|i| std::path::PathBuf::from(format!("track-{i}.wav")))
        .collect::<Vec<_>>();
    let both = paths.iter().chain(paths.iter()).cloned().collect();
    let start = Instant::now();
    app.import(both, false);
    let first = start.elapsed();
    assert!(app.registering() && app.library.rows.len() <= 128);
    app.preparation_paused = true;
    let ctx = Context::default();
    view::style(&ctx);
    let mut times = vec![];
    while app.busy() {
        let t = Instant::now();
        frame(&mut app, &ctx, vec![]);
        times.push(t.elapsed());
        assert!(start.elapsed() < Duration::from_secs(30));
    }
    times.sort();
    println!(
        "Registration entry {first:?}, {} offscreen frames including UI, p95 {:?}, worst {:?}",
        times.len(),
        times[(95 * times.len()).div_ceil(100) - 1],
        times.last().unwrap()
    );
    assert_eq!(app.queued(), 10000);
    assert_eq!(app.library.rows.len(), 10000);
    app.search = "track-9999".into();
    let now = Instant::now();
    let output = frame(&mut app, &ctx, vec![]);
    println!("Search and draw {:?}", now.elapsed());
    assert!(
        output.shapes.iter().any(
            |item| matches!(&item.shape,egui::Shape::Text(t) if t.galley.text()=="track-9999")
        )
    );
    assert!(!app.busy());
}

#[test]
fn quitting_during_registration_preserves_all_paths() {
    let state = std::env::temp_dir().join(format!("openplay-import-{}.json", std::process::id()));
    assert!(!state.exists());
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(
        (0..500)
            .map(|i| std::path::PathBuf::from(format!("track-{i}.wav")))
            .collect(),
        false,
    );
    assert!(app.registering());
    drop(app);
    let saved = library::Library::open(Some(state.clone())).unwrap();
    assert_eq!(saved.rows.len(), 500);
    assert!(saved.rows.iter().all(|r| r.overview.is_empty()));
    fs::remove_file(state).unwrap();
}

#[test]
fn unchanged_reload_preserves_library_query_and_updates_deck() {
    let dir = std::env::temp_dir().join(format!("openplay-reload-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("track.wav");
    let file = dir.join("library.json");
    fs::write(&path, recovery::fixture_wav()).unwrap();
    {
        let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
        app.import(vec![path.clone()], false);
        recovery::settle(&mut app);
    }
    // A round trip through disk quantizes the preview to bytes.
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let row = app.library.rows[0].clone();
    assert!(!row.overview.is_empty());
    let generation = app.generation;
    app.request(0, 3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&path));
    assert!(
        app.audio
            .edit(|e| e.decks[3].track.is_some() && !e.decks[3].playing)
    );
    assert_eq!(app.generation, generation);
    assert!(std::sync::Arc::ptr_eq(&row, &app.library.rows[0]));
    app.capture_session();
    assert!(app.has_session());

    app.library.edit_row(0).tags.album = "Stale album".into();
    app.request(0, 1);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[1].as_ref(), Some(&path));
    assert!(app.library.rows[0].tags.album.is_empty());
    assert_ne!(app.generation, generation);
    drop(app);
    fs::remove_file(path).unwrap();
    fs::remove_file(file).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn cancel_preparation_preserves_decks_and_resumes_missing_after_restart() {
    let root = std::env::temp_dir().join(format!("openplay-resume-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("state.json");
    let paths = ["ready", "waiting", "load", "queued"].map(|name| root.join(format!("{name}.wav")));
    for p in &paths {
        fs::write(p, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![paths[0].clone()], true);
    recovery::settle(&mut app);
    app.act(0, engine::Deck::toggle);
    app.import(paths[1..].to_vec(), false);
    app.tick();
    // Discard the active background result as well as future queued decodes.
    app.cancel_preparation();
    app.request(2, 3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&paths[2]));
    assert!(
        app.audio
            .edit(|e| e.decks[0].playing && !e.decks[3].playing)
    );
    assert!(app.library.rows[1].overview.is_empty());
    assert!(app.library.rows[3].overview.is_empty());
    let ctx = Context::default();
    view::style(&ctx);
    let menu = |app: &mut Studio, label: &str| {
        recovery::click_label(app, &ctx, "Library ▾");
        recovery::click_label(app, &ctx, label);
    };
    app.preparation_paused = true;
    app.import(vec![paths[1].clone(), paths[3].clone()], false);
    menu(&mut app, "Cancel preparation");
    assert_eq!(app.queued(), 0);
    assert!(app.audio.edit(|e| e.decks[0].playing));
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    frame(&mut app, &ctx, vec![]);
    assert!(!app.busy() && !app.preparing());
    assert!(app.library.rows[1].overview.is_empty());
    let ready = app.library.rows[0].clone();
    fs::remove_file(&paths[0]).unwrap();
    menu(&mut app, "Prepare missing previews");
    recovery::settle(&mut app);
    assert!(app.failed.is_empty());
    assert!(std::sync::Arc::ptr_eq(&ready, &app.library.rows[0]));
    assert_eq!(app.library.rows.len(), 4);
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    assert!(app.loaded.iter().all(Option::is_none));
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancel_preparation_keeps_registering_old_batches_and_allows_new_work() {
    let root = std::env::temp_dir().join(format!("openplay-batches-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut app = Studio::new(2, None, false).unwrap();
    app.import(
        (0..270)
            .map(|i| root.join(format!("not-present-{i}.wav")))
            .collect(),
        false,
    );
    let folder = root.join("crate");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("old.wav"), recovery::fixture_wav()).unwrap();
    app.import_folder(folder);
    assert!(app.registering());
    app.cancel_preparation();
    let new = root.join("new.wav");
    fs::write(&new, recovery::fixture_wav()).unwrap();
    app.import(vec![new.clone()], false);
    recovery::settle(&mut app);
    assert_eq!(app.library.rows.len(), 272);
    assert_eq!(app.library.crates().len(), 1);
    assert_eq!(app.library.crates()[0].tracks.len(), 1);
    assert_eq!(
        app.library
            .rows
            .iter()
            .filter(|r| !r.overview.is_empty())
            .count(),
        1
    );
    assert!(
        !app.library.rows[app.library.index(&new).unwrap()]
            .overview
            .is_empty()
    );
    assert!(app.failed.is_empty());
    drop(app);
    fs::remove_dir_all(root).unwrap();
}
