use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::{fs, path::PathBuf, sync::Arc};

struct Temp(PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("openplay-{tag}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
#[test]
fn relocate_rejects_an_alias_claimed_during_review_after_restore() {
    let dir = Temp::new("relocation-owner");
    let state = dir.0.join("library.json");
    let original = dir.0.join("source.wav");
    let alias = dir.0.join("alias.wav");
    let folder = dir.0.join("USB");
    fs::create_dir(&folder).unwrap();
    let moved = folder.join("moved.wav");
    fs::write(&original, fixture_wav()).unwrap();
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        app.import(vec![original.clone(); 4], true);
        settle(&mut app);
        app.audio.edit(|e| e.decks[3].seek(0.35));
    }
    fs::rename(&original, &moved).unwrap();
    let mut app = Studio::new(2, Some(state), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.missing_assignment(3), Some(0));
    app.find_moved(folder).unwrap();
    settle(&mut app);
    assert_eq!(app.relocation.report.as_ref().unwrap().matches.len(), 1);

    fs::hard_link(&moved, &alias).unwrap();
    app.import(vec![alias.clone()], false);
    settle(&mut app);
    let result = app.apply_moves();
    settle(&mut app);
    assert_eq!(app.library.index(&original), Some(0));
    assert_eq!(app.library.index(&moved), None);
    assert_eq!(app.library.index(&alias), Some(1));
    assert!(result.unwrap_err().contains("Find moved tracks again"));
    assert!(app.relocation.report.is_none());
    assert_eq!(app.missing_assignment(3), Some(0));
    fs::rename(&moved, &original).unwrap();
    app.retry_restore(3);
    settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&original));
    app.audio.edit(|e| {
        assert_eq!(e.decks[3].position, 28000.);
        assert!(!e.decks[3].playing);
    });
}

#[test]
fn relocate_keeps_both_matches_in_one_review() {
    let dir = Temp::new("relocation-pair");
    let mut app = Studio::new(2, None, false).unwrap();
    let originals = ["a.wav", "b.wav"].map(|name| dir.0.join(name));
    let moved = ["new-a.wav", "new-b.wav"].map(|name| dir.0.join(name));
    let mut bytes = fixture_wav();
    fs::write(&originals[0], &bytes).unwrap();
    bytes[44 + 128] ^= 1;
    fs::write(&originals[1], &bytes).unwrap();
    app.import(originals.to_vec(), true);
    settle(&mut app);
    for (old, new) in originals.iter().zip(&moved) {
        fs::rename(old, new).unwrap();
    }
    app.find_moved(dir.0.clone()).unwrap();
    settle(&mut app);
    assert_eq!(app.relocation.report.as_ref().unwrap().matches.len(), 2);
    app.apply_moves().unwrap();
    settle(&mut app);
    assert_eq!(app.loaded[..2], moved.map(Some));
}

#[test]
fn relocate_review_guards_stale_audio_and_keeps_playing_decks() {
    let dir = Temp::new("relocation");
    let state = dir.0.join("library.json");
    let original = dir.0.join("source.wav");
    let folder = dir.0.join("USB");
    fs::create_dir(&folder).unwrap();
    let moved = folder.join("new name.wav");
    let bytes = fixture_wav();
    let mut different = bytes.clone();
    different[44 + 70344] ^= 1;
    fs::write(&original, &bytes).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![original.clone(); 4], true);
    settle(&mut app);
    let row = app.library.index(&original).unwrap();
    app.library.edit_row(row).cues[0] = Some(2.);
    app.library.edit_row(row).loops[0] = Some([2., 3.]);
    let preview = app.library.rows[row].overview.clone();
    let audio = app.audio.edit(|e| {
        e.decks.each_mut().map(|d| {
            d.toggle();
            d.track.clone().unwrap()
        })
    });
    fs::rename(&original, &moved).unwrap();
    fs::write(folder.join("source.wav"), &different).unwrap();
    app.find_moved(folder.clone()).unwrap();
    settle(&mut app);
    assert_eq!(app.relocation.report.as_ref().unwrap().matches.len(), 1);
    assert_eq!(app.library.index(&moved), None);
    fs::write(&moved, &different).unwrap();
    app.apply_moves().unwrap();
    settle(&mut app);
    assert_eq!(app.library.index(&original), Some(row));
    fs::write(&moved, &bytes).unwrap();
    app.find_moved(folder.clone()).unwrap();
    settle(&mut app);
    fs::write(&original, &bytes).unwrap();
    app.apply_moves().unwrap();
    settle(&mut app);
    assert_eq!(app.library.index(&original), Some(row));
    fs::remove_file(&original).unwrap();
    app.find_moved(folder.clone()).unwrap();
    app.relocation.cancel();
    settle(&mut app);
    assert!(app.relocation.report.is_none());
    app.find_moved(folder).unwrap();
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    for name in [
        "Library ▾",
        "Files and playlists…",
        "source.wav → new name.wav",
        "Relink matched tracks",
    ] {
        click_label(&mut app, &ctx, name);
    }
    assert_eq!(app.library.index(&original), Some(row));
    assert!(!app.relocation.running());
    click_label(&mut app, &ctx, "source.wav → new name.wav");
    click_label(&mut app, &ctx, "Relink matched tracks");
    settle(&mut app);
    assert_eq!(app.library.index(&moved), Some(row), "{}", app.message);
    assert_eq!(app.library.index(&original), None);
    assert!(Arc::ptr_eq(&app.library.rows[row].overview, &preview));
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&moved)));
    assert!(!app.audible);
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 256], 8000);
        for (i, d) in e.decks.iter().enumerate() {
            assert!(d.playing && d.position > 0.);
            assert!(Arc::ptr_eq(d.track.as_ref().unwrap(), &audio[i]));
        }
    });
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.index(&moved), Some(row));
    assert_eq!(saved.rows[row].cues[0], Some(2.));
    assert_eq!(saved.rows[row].loops[0], Some([2., 3.]));
    assert!(saved.rows[row].matches_preview(&audio[0].overview));
    assert_eq!(fs::read(moved).unwrap(), bytes);
}

#[test]
fn playlist_registers_references_and_exports_saved_order() {
    let dir = Temp::new("exchange");
    let state = dir.0.join("library.json");
    let playlist = dir.0.join("Opening.m3u");
    let out = dir.0.join("result.m3u8");
    let track = dir.0.join("one.wav");
    let missing = dir.0.join("offline.wav");
    fs::write(&track, fixture_wav()).unwrap();
    fs::write(&playlist, "#EXTM3U\noffline.wav\none.wav\noffline.wav\n").unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import_drop(vec![playlist], studio::Destination::NewCrates);
    settle(&mut app);
    assert_eq!(app.library.rows.len(), 2, "{}", app.message);
    assert_eq!(app.library.crates()[0].tracks, [0, 1]);
    assert_eq!(app.library.crates()[0].name, "Opening");
    assert!(!app.library.rows[1].overview.is_empty());
    assert!(app.loaded.iter().all(Option::is_none));
    app.export_playlist(0, out.clone()).unwrap();
    settle(&mut app);
    assert_eq!(library::playlist::read(&out).unwrap(), [missing, track]);
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.crates()[0].tracks, [0, 1]);
}

#[test]
#[ignore = "four local MP3 references in the supplied test folder"]
fn relocate_four_real_references_without_moving_originals() {
    let dir = Temp::new("rescan");
    let state = dir.0.join("state.json");
    let paths: Vec<_> = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .take(4)
        .collect();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(120);
        while app.busy() {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    app.import(paths.clone(), true);
    wait(&mut app);
    let set = app.library.create_crate("Warmup").unwrap();
    app.library.append_tracks(set, vec![2, 1, 0, 3]).unwrap();
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(app.library.index(path), Some(i));
        app.library.edit_row(i).cues[0] = Some(2.);
        let offline = dir.0.join(format!("old-{i}.mp3"));
        app.library.move_reference(i, offline.clone()).unwrap();
        app.loaded[i] = Some(offline);
        app.act(i, engine::Deck::toggle);
    }
    let folder = paths[0].parent().unwrap();
    app.find_moved(folder.to_owned()).unwrap();
    wait(&mut app);
    let report = app.relocation.report.as_ref().unwrap();
    println!(
        "{} checked · {} missing · {} unique matches",
        app.relocation.checked(),
        report.missing,
        report.matches.len()
    );
    assert_eq!(report.matches.len(), 4);
    app.apply_moves().unwrap();
    wait(&mut app);
    assert!(!app.audible);
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(app.loaded[i].as_ref(), Some(path));
        assert_eq!(app.library.index(path), Some(i));
    }
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 512], 48000);
        assert!(e.decks.iter().all(|d| d.playing && d.position > 0.));
    });
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.crates()[set].tracks, [2, 1, 0, 3]);
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(saved.index(path), Some(i));
        assert_eq!(saved.rows[i].cues[0], Some(2.));
        assert!(!saved.rows[i].overview.is_empty());
    }
}
