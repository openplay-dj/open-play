use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn reused_path_cannot_inherit_cues_and_relink_retries_only_missing_deck() {
    let dir = std::env::temp_dir().join(format!("openplay-identity-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("external.wav");
    let moved = dir.join("moved.wav");
    let other = dir.join("internal.wav");
    let library = dir.join("library.json");
    let mut bytes = fixture_wav();
    fs::write(&original, &bytes).unwrap();
    fs::write(&other, &bytes).unwrap();
    {
        let mut app = Studio::new(4, Some(library.clone()), false).unwrap();
        app.import(
            vec![other.clone(), other.clone(), other, original.clone()],
            true,
        );
        settle(&mut app);
        // This check needs a sample-exact mark independent of the detected grid.
        app.audio.edit(|e| {
            e.decks[3].quantize = false;
            e.decks[3].seek(0.35);
        });
        app.hotcue(3, 0, false);
    }

    fs::rename(&original, &moved).unwrap();
    // Same duration and same compact preview. Only one PCM sample changed.
    bytes[44 + 128] ^= 1;
    fs::write(&original, &bytes).unwrap();
    let mut app = Studio::new(2, Some(library.clone()), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert!(app.loaded[3].is_none(), "wrong recording loaded on D");
    assert!(app.failed.contains(&1));
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    let digest = app.library.rows[1].pcm_sha256;
    let cached = app.library.rows[1].overview.clone();
    app.message.clear();
    click_label(&mut app, &Context::default(), "Retry");
    settle(&mut app);
    assert!(app.failed.contains(&1));
    assert!(app.message.contains("Different audio"), "{}", app.message);
    assert_eq!(app.library.rows[1].pcm_sha256, digest);
    assert_eq!(app.library.rows[1].overview, cached);
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    assert!(app.loaded[3].is_none());
    app.request(1, 3);
    settle(&mut app);
    assert_eq!(app.missing_assignment(3), Some(1));
    app.request(1, 0);
    settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&app.library.rows[0].path));
    app.act(0, engine::Deck::toggle);
    app.relink(1, moved.clone());
    settle(&mut app);
    assert!(app.loaded[3].is_none());
    click_label(&mut app, &Context::default(), "Retry D");
    settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&moved));
    app.audio.edit(|e| {
        assert!(e.decks[0].playing);
        assert!(!e.decks[3].playing);
        assert_eq!(e.decks[3].position, 28000.);
    });
    app.import(vec![original.clone()], false);
    settle(&mut app);
    assert_eq!(app.library.rows.len(), 3);

    assert_eq!(app.library.rows[2].cues[0], None);
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    drop(app);
    let saved = library::Library::open(Some(library)).unwrap();
    assert!(saved.rows[1].overview == saved.rows[2].overview);
    assert_ne!(saved.rows[1].pcm_sha256, saved.rows[2].pcm_sha256);
    assert_eq!(fs::read(original).unwrap(), bytes);
    assert_eq!(fs::read(moved).unwrap(), fixture_wav());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reconnected_source_survives_rejected_relink_and_stale_save() {
    let dir = std::env::temp_dir().join(format!("openplay-reconnect-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("library.json");
    let external = dir.join("external.wav");
    let local = dir.join("internal.wav");
    let wrong = dir.join("different.wav");
    let mut data = fixture_wav();
    fs::write(&external, &data).unwrap();
    fs::write(&local, &data).unwrap();
    data[113] ^= 1;
    fs::write(&wrong, &data).unwrap();
    {
        let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
        app.import(
            vec![local.clone(), local.clone(), local, external.clone()],
            true,
        );
        settle(&mut app);
        // This check needs a sample-exact mark independent of the detected grid.
        app.audio.edit(|e| {
            e.decks[3].quantize = false;
            e.decks[3].seek(0.35);
        });
        app.hotcue(3, 0, false);
    }
    let moved = dir.join("detached.wav");
    fs::rename(&external, &moved).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.missing_assignment(3), Some(1));
    app.act(0, engine::Deck::toggle);
    let before = app.audio.edit(|e| e.decks[0].track.clone().unwrap());
    fs::rename(&moved, &external).unwrap();
    app.relink(1, wrong);
    // The chosen replacement has not been validated when D is retried.
    app.retry_restore(3);
    settle(&mut app);
    let recovered = app.loaded[3].as_ref() == Some(&external);
    let transport = app.audio.edit(|e| {
        assert!(
            e.decks[0].playing
                && std::sync::Arc::ptr_eq(&before, e.decks[0].track.as_ref().unwrap())
        );
        (!e.decks[3].playing, e.decks[3].position)
    });
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    let stale = file.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::write(&stale, "leave intact").unwrap();
    app.library.edit_row(1).cues[1] = Some(2.5);
    let saved = app.library.save();
    let cue = library::Library::open(Some(file)).unwrap().rows[1].cues[1];
    assert_eq!(fs::read(&stale).unwrap(), b"leave intact");
    drop(app);
    fs::remove_dir_all(dir).unwrap();
    println!("Retry D: {recovered}, state: {transport:?}, save: {saved:?}");
    assert!(recovered);
    assert_eq!(transport, (true, 28000.));
    saved.unwrap();
    assert_eq!(cue, Some(2.5));
}

#[test]
fn final_unload_does_not_resurrect_a_previous_session() {
    let dir = std::env::temp_dir().join(format!("openplay-eject-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("library.json");
    let path = dir.join("clip.wav");
    fs::write(&path, fixture_wav()).unwrap();
    {
        let mut app = Studio::new(2, Some(file.clone()), false).unwrap();
        app.import(vec![path.clone()], true);
        settle(&mut app);
        app.capture_session();
        assert!(app.has_session());
        app.unload(0);
    }
    let app = Studio::new(2, Some(file), false).unwrap();
    let resurrected = app.has_session();
    assert_eq!(app.library.rows[0].path, path);
    assert!(!app.library.rows[0].overview.is_empty());
    drop(app);
    fs::remove_dir_all(dir).unwrap();
    assert!(!resurrected, "explicit Unload restored an ejected deck");
}
