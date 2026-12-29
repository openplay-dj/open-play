use super::*;
use egui::{Key, Modifiers};

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn tap(k: Key) -> Vec<Event> {
    vec![key(k, true), key(k, false)]
}

#[test]
fn transport_keys_keep_cue_owners_separate() {
    let path = std::env::temp_dir().join(format!("openplay-keys-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let states = |app: &Studio| app.audio.edit(|e| e.decks.each_ref().map(|d| d.playing));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(Key::I, true), key(Key::K, true)]);
    assert_eq!(app.held, [true, true, false, false]);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 512], 8000));
    frame(&mut app, &ctx, vec![key(Key::I, false)]);
    assert_eq!(states(&app), [false, true, false, false]);
    assert!(app.library.history().is_empty());
    frame(&mut app, &ctx, tap(Key::S));
    frame(&mut app, &ctx, vec![key(Key::K, false)]);
    assert_eq!(states(&app), [false, true, false, false]);
    assert_eq!(app.library.history().len(), 1);
    frame(&mut app, &ctx, tap(Key::K));
    assert_eq!(states(&app), [false; 4]);
    frame(&mut app, &ctx, vec![key(Key::I, true)]);
    assert!(app.held[0]);
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    assert_eq!(states(&app), [false; 4]);
    assert_eq!(app.held, [false; 4]);
    let mut modified = tap(Key::W);
    for e in &mut modified {
        if let Event::Key { modifiers, .. } = e {
            *modifiers = Modifiers::COMMAND;
        }
    }
    frame(&mut app, &ctx, modified);
    assert_eq!(states(&app), [false; 4]);
    frame(&mut app, &ctx, tap(Key::W));
    assert_eq!(states(&app), [true, false, false, false]);
    frame(&mut app, &ctx, tap(Key::W));
    assert_eq!(states(&app), [false; 4]);
}

#[test]
#[ignore = "five local tracks with beat grids, no output device"]
fn muted_linked_replacement_from_library() {
    let tracks: Vec<_> = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .take(5)
        .collect();
    assert_eq!(tracks.len(), 5);
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    assert!(!app.library.maintain_sync_on_load);
    app.import(tracks[..4].to_vec(), true);
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(120);
        while app.busy() {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(&mut app);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, tap(Key::W));
    app.audio.edit(|e| {
        assert!(e.decks[0].playing);
        for i in 1..4 {
            e.sync(i).unwrap();
            e.decks[i].toggle();
        }
        e.render(&mut [[0.; 2]; 4096], 48000);
    });
    frame(&mut app, &ctx, tap(Key::W));
    let before = app.audio.edit(|e| {
        assert!(!e.decks[0].playing && e.decks[0].synced);
        assert_eq!(e.master_deck, Some(1));
        e.decks.each_ref().map(|d| (d.rate, d.position))
    });
    recovery::click_label(&mut app, &ctx, "Library ▾");
    frame(&mut app, &ctx, tap(Key::W));
    assert!(!app.audio.edit(|e| e.decks[0].playing));
    recovery::click_label(&mut app, &ctx, "Maintain Sync on track load");
    assert!(app.library.maintain_sync_on_load);
    frame(&mut app, &ctx, tap(Key::Escape));
    frame(&mut app, &ctx, vec![]);
    let row = app.library.add(tracks[4].clone());
    app.load_from_library(row, 0);
    frame(&mut app, &ctx, tap(Key::W));
    wait(&mut app);
    assert_eq!(app.loaded[0], Some(tracks[4].clone()));
    let after = app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| (d.playing, d.synced, d.rate, d.position))
    });
    assert!(after[0].1 && !after[0].0);
    for i in 1..4 {
        assert!(after[i].0 && after[i].3 > before[i].1);
        assert!((after[i].2 - before[i].0).abs() < 1e-5);
    }
    frame(&mut app, &ctx, tap(Key::W));
    let (beats, bpms, playing) = app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 4096], 48000);
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        let bpms = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().local_bpm(d.position) * d.rate);
        (beats, bpms, e.decks.each_ref().map(|d| d.playing))
    });
    println!("After replacing A, effective BPM {bpms:?}, beats {beats:?}");
    assert_eq!(playing, [true; 4]);
    for i in 0..4 {
        let gap = beats[i] - beats[1];
        assert!((bpms[i] - bpms[1]).abs() < 1e-4);
        assert!((gap - gap.round()).abs() < 1e-4);
    }
    app.stop_all();
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
}

#[test]
fn transport_keys_yield_to_search_and_pause_all() {
    let path = std::env::temp_dir().join(format!("openplay-key-guard-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(2, None, false).unwrap();
    app.import(vec![path.clone(); 2], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let silence = |app: &Studio| assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    let pos = text_position(&mut app, &ctx, "Pause all");
    frame(&mut app, &ctx, tap(Key::W));
    assert!(app.audio.edit(|e| e.decks[0].playing));
    let mut events = vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
    ];
    events.extend(tap(Key::S));
    frame(&mut app, &ctx, events);
    pointer(&mut app, &ctx, pos.x, pos.y, false);
    silence(&app);
    let search = text_position(&mut app, &ctx, "Search tracks or type:flac");
    click(&mut app, &ctx, search.x, search.y);
    let mut typing = tap(Key::W);
    typing.push(Event::Text("w".into()));
    frame(&mut app, &ctx, typing);
    assert_eq!(app.search, "w");
    silence(&app);
}

#[test]
fn sync_bar_preference_reaches_transport_and_reopens() {
    let root = std::env::temp_dir().join(format!("openplay-bar-sync-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("prefs.json");
    let mut app = Studio::new(4, Some(path.clone()), false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    assert!(!app.audio.edit(|e| e.bar_sync));
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "Align Sync to bars");
    assert!(app.library.bar_sync && app.audio.edit(|e| e.bar_sync));
    drop(app);
    let app = Studio::new(2, Some(path), false).unwrap();
    assert!(app.library.bar_sync && app.audio.edit(|e| e.bar_sync));
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}
