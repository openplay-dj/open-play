use super::*;
use recovery::{fixture_wav, settle};
use std::{fs, path::PathBuf, sync::Arc};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reimport_rechecks_a_failed_cached_source_without_touching_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-reimport-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Temp(dir);
    let path = dir.0.join("returning.wav");
    let offline = dir.0.join("offline.wav");
    let mut bytes = fixture_wav();
    fs::write(&path, &bytes).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone()], true);
    settle(&mut app);
    app.library.edit_row(0).cues[0] = Some(3.5);
    let cached = app.library.rows[0].clone();
    assert!(cached.pcm_sha256.is_some() && !cached.overview.is_empty());
    let playing = app.audio.edit(|e| {
        e.decks[0].toggle();
        e.decks[0].track.clone().unwrap()
    });

    fs::rename(&path, &offline).unwrap();
    app.request(0, 3);
    settle(&mut app);
    assert!(app.failed.contains(&0));
    let loaded = app.loaded.clone();
    assert!(loaded[3].is_none());

    // A single changed sample is enough to reject an apparent reconnection.
    bytes[44 + 128] ^= 1;
    fs::write(&path, &bytes).unwrap();
    app.import(vec![path.clone()], false);
    settle(&mut app);
    assert!(app.failed.contains(&0));
    assert!(app.message.contains("Different audio"), "{}", app.message);
    assert_eq!(app.library.rows[0].pcm_sha256, cached.pcm_sha256);
    assert_eq!(app.library.rows[0].overview, cached.overview);

    fs::remove_file(&path).unwrap();
    fs::rename(&offline, &path).unwrap();
    app.import(vec![path.clone(), path.clone()], false);
    assert!(app.failed.contains(&0));
    assert_eq!(app.queued(), 1);
    settle(&mut app);
    assert!(app.failed.is_empty(), "{}", app.message);
    assert_eq!(app.library.rows.len(), 1);
    let row = &app.library.rows[0];
    assert_eq!(row.pcm_sha256, cached.pcm_sha256);
    assert_eq!(row.overview, cached.overview);
    assert_eq!(row.cues[0], Some(3.5));
    assert_eq!(app.loaded, loaded);
    assert!(!app.audible);
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 256], 8000);
        let a = &e.decks[0];
        assert!(a.playing && a.position > 0.);
        assert!(Arc::ptr_eq(a.track.as_ref().unwrap(), &playing));
        assert!(e.decks[3].track.is_none());
    });

    app.import(vec![path], false);
    assert_eq!(app.queued(), 0, "healthy cached tracks need no retry");
}
