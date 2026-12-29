use super::*;
#[test]
#[ignore = "uses the eight local reference tracks without opening an output device"]
fn manual_fields_during_muted_mix() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 8);
    let mut app = Studio::new(4, None, false).unwrap();
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(90);
        while app.busy() {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    app.import(files[..4].to_vec(), true);
    wait(&mut app);
    app.audio.edit(|engine| {
        for deck in &mut engine.decks {
            deck.toggle();
        }
        for d in 1..4 {
            engine.sync(d).unwrap();
        }
    });
    let keep = app.library.rows.clone();
    app.library.import_analysis.enabled = false;
    app.import(files[4..].to_vec(), false);
    wait(&mut app);
    assert!(
        app.library.rows[4..]
            .iter()
            .all(|r| !r.overview.is_empty() && r.key.is_none() && r.bpm.is_none())
    );
    app.analyze_rows(
        0..8,
        Options {
            tempo: false,
            replace_key: true,
            ..Default::default()
        },
    );
    wait(&mut app);
    let keys = app.library.rows[4..]
        .iter()
        .map(|r| r.key.clone())
        .collect::<Vec<_>>();
    println!("Key-only batch · {}", app.message);
    let unknown = keys.iter().filter(|k| k.is_none()).count();
    if unknown > 0 {
        assert!(
            app.message.contains(&format!("{unknown} unknown keys")),
            "missing detector decision"
        );
    }
    assert!(app.message.contains("0 failed"));
    assert!(
        app.library.rows[4..]
            .iter()
            .all(|r| r.timing.fixed.is_none() && r.bpm.is_none())
    );
    app.analyze_rows(
        0..8,
        Options {
            key: false,
            replace_tempo: true,
            ..Default::default()
        },
    );
    wait(&mut app);
    let grids = app.library.rows[4..]
        .iter()
        .filter(|r| r.batch_grid)
        .count();
    println!(
        "{} supported keys, {grids} grids in four unloaded files. {}",
        keys.iter().flatten().count(),
        app.message
    );
    assert!(grids > 0 && app.failed.is_empty());
    assert!(app.library.rows[4..].iter().map(|r| &r.key).eq(keys.iter()));
    assert!(
        keep.iter()
            .zip(&app.library.rows)
            .all(|(old, row)| std::sync::Arc::ptr_eq(old, row))
    );
    app.audio.edit(|engine| {
        assert_eq!(engine.master_deck, Some(0));
        assert!(engine.decks.iter().all(|d| d.playing && d.position > 0.));
        assert!(engine.decks[1..].iter().all(|d| d.synced));
    });
    app.stop_all();
    assert!(!app.audible);
}
