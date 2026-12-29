use super::*;
use recovery::{fixture_wav, settle};
use std::fs;

#[test]
fn backup_guards_and_four_deck_recovery_roundtrip() {
    let root = std::env::temp_dir().join(format!("openplay-backup-mix-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let state = root.join("library.json");
    let export = root.join("set.json");
    let bad = root.join("broken.json");
    let source = root.join("track.wav");
    let wav = fixture_wav();
    fs::write(&source, &wav).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    app.audio.edit(|e| {
        for (i, deck) in e.decks.iter_mut().enumerate() {
            deck.seek(0.1 * (i + 1) as f64)
        }
    });
    app.hotcue(3, 0, false);
    app.library.crate_from_folder("Mix", vec![0]).unwrap();
    app.set_route(3, engine::Route::Thru);
    settle_writer(&mut app);
    app.export_backup(export.clone()).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&export).unwrap()).unwrap();
    json["rows"][0]["cues"] = serde_json::Value::Null;
    fs::write(&bad, serde_json::to_vec(&json).unwrap()).unwrap();
    app.library.rename_crate(0, "Current").unwrap();
    app.mark_dirty();
    app.save();
    assert!(
        app.stage_restore(export.clone())
            .unwrap_err()
            .contains("save")
    );
    settle_writer(&mut app);
    let disk = fs::read(&state).unwrap();
    assert!(app.stage_restore(bad).is_err());
    assert!(app.restore_summary().is_none());
    app.stage_restore(export.clone()).unwrap();
    app.act(0, engine::Deck::toggle);
    assert!(app.apply_restore().unwrap_err().contains("Pause"));
    assert!(app.audio.edit(|e| e.decks[0].playing));
    app.stop_all();
    app.request(0, 3);
    assert!(app.apply_restore().unwrap_err().contains("loads"));
    app.stop_all();
    app.import(vec![root.join("missing.wav")], false);
    app.preparation_paused = true;
    assert!(app.apply_restore().unwrap_err().contains("Resume"));
    assert_eq!(app.library.crates()[0].name, "Current");
    assert!(app.loaded.iter().all(Option::is_some));
    assert_eq!(fs::read(&source).unwrap(), wav);
    // Nothing reorders or replaces the old crate before explicit confirmation.
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&disk).unwrap()["crates"][0]["name"],
        "Current"
    );
    app.preparation_paused = false;
    settle(&mut app);
    settle_writer(&mut app);
    app.cancel_restore_backup();
    app.stage_restore(export.clone()).unwrap();
    fs::write(&export, b"changed after review").unwrap();
    app.apply_restore().unwrap();
    assert!(!app.saving() && app.loaded.iter().all(Option::is_none));
    assert!(app.failed.is_empty() && app.has_session());
    drop(app);
    let undo = fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("open-play-before-restore-")
        })
        .unwrap();
    let prior = library::Library::read_backup(&undo).unwrap();
    assert_eq!(prior.crates()[0].name, "Current");
    assert_eq!(prior.rows.len(), 2);
    let mut app = Studio::new(2, Some(state), false).unwrap();
    assert_eq!(app.library.crates()[0].name, "Mix");
    assert_eq!(app.library.rows[0].cues[0], Some(4.));
    assert!(!app.library.rows[0].overview.is_empty());
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.count, 4);
    let decks = app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| (d.playing, d.position.round() as u64, d.route))
    });
    for (i, (playing, pos, _)) in decks.iter().enumerate() {
        assert!(!playing);
        assert_eq!(*pos, (i as u64 + 1) * 8000);
    }
    assert_eq!(decks[3].2, engine::Route::Thru);
    drop(app);
    assert_eq!(fs::read(source).unwrap(), wav);
    fs::remove_dir_all(root).unwrap();
}
