use super::*;

#[test]
fn first_checkpoint_after_last_load_fails_keeps_ready_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-unsettled-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let checkpoint = dir.join("checkpoint.json");
    let local = dir.join("local.wav");
    fs::write(&local, fixture_wav()).unwrap();
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        let mut tracks = vec![local; 4];
        tracks[3] = dir.join("missing.wav");
        app.import(tracks, true);
        settle(&mut app);
        assert!(app.failed.contains(&1));
        assert!(app.loaded[..3].iter().all(Option::is_some));
        assert!(app.loaded[3].is_none());
        app.audio.edit(|e| e.decks[2].seek(0.75));
        app.tick();
        settle_writer(&mut app);
        assert!(app.save_error.is_none());
        // Take the actual checkpoint before clean shutdown can repair it.
        fs::copy(&state, &checkpoint).unwrap();
    }
    let mut resumed = Studio::new(2, Some(checkpoint), false).unwrap();
    resumed.restore_session();
    settle(&mut resumed);
    let restored = resumed.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| d.track.as_ref().map(|_| (d.position, d.playing)))
    });
    drop(resumed);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        restored,
        [
            Some((0., false)),
            Some((0., false)),
            Some((60000., false)),
            None
        ]
    );
}

#[test]
fn restore_saved_deck_layout_and_hidden_positions() {
    let dir = std::env::temp_dir().join(format!("openplay-layout-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let local = dir.join("local.wav");
    fs::write(&local, fixture_wav()).unwrap();
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        app.import(vec![local.clone(); 2], true);
        settle(&mut app);
    }
    let restored_layout;
    {
        let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
        app.restore_session();
        settle(&mut app);
        restored_layout = app.count;
        app.set_count(4);
        app.request(0, 2);
        app.request(0, 3);
        settle(&mut app);
        app.audio.edit(|e| {
            e.decks[2].seek(0.25);
            e.decks[3].seek(0.75);
        });
        app.set_count(2);
    }
    let mut resumed = Studio::new(4, Some(state.clone()), false).unwrap();
    resumed.restore_session();
    settle(&mut resumed);
    let hidden_layout = resumed.count;
    resumed.set_count(4);
    let positions = resumed.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| d.track.as_ref().map(|_| (d.position, d.playing)))
    });
    drop(resumed);
    // Hide C/D before decoding finishes. A restore keeps its paused positions,
    // while an ordinary replacement on a newly hidden deck is cancelled.
    let mut switching = Studio::new(4, Some(state), false).unwrap();
    switching.restore_session();
    switching.request(0, 3);
    switching.set_count(2);
    settle(&mut switching);
    let hidden = switching.audio.edit(|e| {
        e.decks[2].position == 20000.
            && e.decks[3].track.is_none()
            && e.decks.iter().all(|d| !d.playing)
    });
    drop(switching);
    fs::remove_dir_all(dir).unwrap();
    assert!(hidden);
    assert_eq!((restored_layout, hidden_layout), (4, 2));
    assert_eq!(
        positions,
        [0., 0., 20000., 60000.].map(|p| Some((p, false)))
    );
}
