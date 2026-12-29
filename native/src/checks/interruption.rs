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
