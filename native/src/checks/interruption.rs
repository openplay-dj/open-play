use super::*;
use std::{fs, process::Command};

#[test]
fn restart_after_checkpoint_without_shutdown() {
    const CHILD: &str = "OPEN_PLAY_CHECKPOINT_FIXTURE";
    if let Some(dir) = std::env::var_os(CHILD) {
        let dir = std::path::PathBuf::from(dir);
        let mut app = Studio::new(4, Some(dir.join("state.json")), false).unwrap();
        let mut tracks = vec![dir.join("input.wav"); 4];
        tracks[3] = dir.join("external.wav");
        app.import(tracks, true);
        recovery::settle(&mut app);
        app.audio.edit(|e| {
            e.decks[3].seek(0.35);
            e.decks[0].toggle();
        });
        // The first settled tick takes a checkpoint. Leave without Studio::drop.
        app.tick();
        settle_writer(&mut app);
        assert!(app.save_error.is_none() && app.has_session());
        std::process::exit(0);
    }
    let dir = std::env::temp_dir().join(format!("open-play-checkpoint-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("input.wav");
    let state = dir.join("state.json");
    let external = dir.join("external.wav");
    let offline = dir.join("offline.wav");
    fs::write(&external, recovery::fixture_wav()).unwrap();
    fs::write(&source, recovery::fixture_wav()).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "checks::interruption::restart_after_checkpoint_without_shutdown",
        ])
        .env(CHILD, &dir)
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    // Leave one reference offline on the first restore. Partial success must
    // not replace the latest complete session, on tick or on shutdown.
    fs::rename(&external, &offline).unwrap();
    {
        let mut partial = Studio::new(2, Some(state.clone()), false).unwrap();
        let saved = partial.library.session;
        partial.restore_session();
        recovery::settle(&mut partial);
        partial.tick();
        settle_writer(&mut partial);
        assert!(partial.loaded[..3].iter().all(Option::is_some));
        assert!(partial.loaded[3].is_none());
        assert_eq!(partial.library.session, saved);
    }
    fs::rename(&offline, &external).unwrap();
    let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
    assert!(app.has_session() && app.loaded.iter().all(Option::is_none));
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 460., 22.);
    recovery::settle(&mut app);
    assert!(app.loaded.iter().all(Option::is_some));
    app.audio.edit(|e| {
        assert!(e.decks.iter().all(|d| !d.playing));
        assert_eq!(e.decks[3].position, 28000.);
    });
    drop(app);
    fs::remove_file(external).unwrap();
    fs::remove_file(source).unwrap();
    fs::remove_file(state).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn relink_preserves_resume_after_legacy_duration_rounding() {
    let dir = std::env::temp_dir().join(format!("open-play-rounded-resume-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("state.json");
    let moved = dir.join("moved.wav");
    let backup = dir.join("recovered.json");
    fs::write(&moved, recovery::fixture_wav()).unwrap();
    {
        let mut library = library::Library::open(Some(state.clone())).unwrap();
        let row = library.add(dir.join("offline.wav"));
        library.edit_row(row).seconds = 10.0005;
        library.edit_row(row).cues[0] = Some(9.999);
        library.edit_row(row).loops[0] = Some([8., 10.]);
        library.session = serde_json::from_value(serde_json::json!({"decks":[
            {"row":row,"seconds":3.5}, null, null, {"row":row,"seconds":10.0005}
        ]}))
        .unwrap();
        library.save().unwrap();
    }
    {
        let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
        assert!(app.has_session());
        app.relink(0, moved.clone());
        recovery::settle(&mut app);
        assert_eq!(app.library.index(&moved), Some(0));
        assert!(app.has_session());
        app.export_backup(backup.clone()).unwrap();
    }
    let mut resumed = Studio::new(2, Some(state.clone()), false).unwrap();
    resumed.restore_session();
    recovery::settle(&mut resumed);
    assert_eq!(resumed.count, 4);
    assert_eq!(resumed.library.rows[0].cues[0], Some(9.999));
    assert_eq!(resumed.library.rows[0].loops[0], Some([8., 10.]));
    resumed.audio.edit(|e| {
        assert!(e.decks.iter().all(|d| !d.playing));
        assert_eq!(e.decks[0].position, 28000.);
        assert_eq!(e.decks[3].position, 80000.);
    });
    drop(resumed);
    for path in [backup, moved, state] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn failed_mixer_edit_keeps_the_committed_library_on_unwind() {
    let dir = std::env::temp_dir().join(format!("openplay-unwind-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("state.json");
    let result = std::panic::catch_unwind(|| {
        let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
        app.library.create_crate("Kept").unwrap();
        app.mark_dirty();
        app.save();
        app.library.create_crate("Uncommitted").unwrap();
        app.mark_dirty();
        app.audio.edit(|_| panic!("controlled interrupted edit"));
    });
    let saved = library::Library::open(Some(state)).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        result.unwrap_err().downcast_ref::<&str>(),
        Some(&"controlled interrupted edit")
    );
    assert_eq!(saved.crates().len(), 1);
    assert_eq!(saved.crates()[0].name, "Kept");
}
