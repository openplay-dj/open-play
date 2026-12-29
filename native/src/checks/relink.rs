#![cfg(unix)]

use super::Studio;
use super::recovery::{fixture_wav, settle};
use crate::library::Library;
use std::{fs, os::unix::fs::symlink, path::PathBuf, sync::Arc};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn manual_relink_keeps_aliases_out_of_the_library() {
    let path = std::env::temp_dir().join(format!("openplay-relink-alias-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Temp(path);
    let a = dir.0.join("a.wav");
    let b = dir.0.join("b.wav");
    let moved = dir.0.join("moved.wav");
    let hard = dir.0.join("hard.wav");
    let link = dir.0.join("link.wav");
    let alt_case = dir.0.join("B.WAV");
    let sub = dir.0.join("sub");
    fs::create_dir(&sub).unwrap();
    let bytes = fixture_wav();
    fs::write(&a, &bytes).unwrap();
    fs::write(&b, &bytes).unwrap();
    fs::hard_link(&b, &hard).unwrap();
    symlink(&b, &link).unwrap();

    let mut app = Studio::new(2, None, false).unwrap();
    app.import(vec![a.clone(), b.clone()], true);
    settle(&mut app);
    app.library.edit_row(0).cues[0] = Some(2.);
    app.library.edit_row(1).cues[0] = Some(5.);
    let rows = app.library.rows.clone();
    let loaded = app.loaded.clone();
    let tracks = app.audio.edit(|e| {
        [0, 1].map(|i| {
            e.decks[i].toggle();
            e.decks[i].track.clone().unwrap()
        })
    });
    fs::rename(&a, &moved).unwrap();
    let mut invalid = vec![hard, link, sub.join("../moved.wav")];
    if alt_case.exists() {
        invalid.push(alt_case);
    }
    for candidate in invalid {
        app.relink(0, candidate.clone());
        settle(&mut app);
        assert!(!app.message.is_empty(), "accepted {}", candidate.display());
        assert_eq!(app.loaded, loaded);
        for (i, row) in rows.iter().enumerate() {
            assert!(Arc::ptr_eq(row, &app.library.rows[i]));
            assert_eq!(app.library.index(&row.path), Some(i));
        }
    }

    let backup = dir.0.join("backup.json");
    app.export_backup(backup.clone()).unwrap();
    let restored = Library::read_backup(&backup).unwrap();
    assert_eq!(restored.rows[0].path, a);
    assert_eq!(restored.rows[1].path, b);
    assert_eq!(restored.rows[0].cues[0], Some(2.));
    assert_eq!(restored.rows[1].cues[0], Some(5.));

    // A concurrent import invalidates the worker's ownership snapshot.
    app.relink(0, moved.clone());
    app.library.add(dir.0.join("new.wav"));
    settle(&mut app);
    assert_eq!(app.loaded, loaded);
    assert!(app.message.contains("locations changed"), "{}", app.message);

    // Equal PCM is permitted when the destination is a genuinely separate file.
    app.relink(0, moved.clone());
    settle(&mut app);
    assert_eq!(app.library.index(&moved), Some(0), "{}", app.message);
    assert_eq!(app.loaded[..2], [Some(moved), Some(b)]);
    assert!(!app.audible);
    assert!(app.audio.edit(|e| {
        let before = e.decks.each_ref().map(|d| d.position);
        e.render(&mut [[0.; 2]; 128], 8000);
        tracks.iter().enumerate().all(|(i, track)| {
            let deck = &e.decks[i];
            deck.playing
                && (deck.position - before[i] - 128.).abs() < 1e-6
                && deck.track.as_ref().is_some_and(|t| Arc::ptr_eq(track, t))
        })
    }));
}
