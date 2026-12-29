use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::{fs, path::PathBuf, sync::Arc};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rescan_cached_track_across_disconnect_wrong_file_and_reconnect() {
    let path = std::env::temp_dir().join(format!("openplay-rescan-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Temp(path);
    let drive = dir.0.join("drive");
    let offline = dir.0.join("offline");
    let empty = dir.0.join("empty");
    let state = dir.0.join("library.json");
    let source = drive.join("opening.wav");
    let other = dir.0.join("closing.wav");
    fs::create_dir(&drive).unwrap();
    fs::create_dir(&empty).unwrap();
    let bytes = fixture_wav();
    let mut changed = bytes.clone();
    changed[44 + 70344] ^= 1;
    fs::write(&source, &bytes).unwrap();
    fs::write(&other, &changed).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![source.clone(); 4], true);
    app.import(vec![other], false);
    settle(&mut app);
    let id = app.library.index(&source).unwrap();
    let set = app.library.create_crate("Set").unwrap();
    app.library.append_tracks(set, vec![1, id]).unwrap();
    app.library.edit_row(id).cues[0] = Some(2.);
    app.mark_dirty();
    let original = app.library.rows[id].clone();
    assert!(original.pcm_sha256.is_some() && !original.overview.is_empty());
    let tracks = app.audio.edit(|e| {
        e.decks.each_mut().map(|d| {
            d.toggle();
            d.track.clone().unwrap()
        })
    });
    let ctx = Context::default();
    view::style(&ctx);
    let rescan = |app: &mut Studio| {
        click_label(app, &ctx, "Rescan library");
        settle(app);
        assert!(!app.audible);
        assert_eq!(app.library.index(&source), Some(id));
        let row = &app.library.rows[id];
        assert_eq!(row.pcm_sha256, original.pcm_sha256);
        assert_eq!(row.cues, original.cues);
        assert!(row.matches_preview(&tracks[0].overview));
        assert_eq!(app.library.crates()[set].tracks, [1, id]);
        assert!(!app.failed.contains(&1));
    };

    fs::rename(&drive, &offline).unwrap();
    click_label(&mut app, &ctx, "Library ▾");
    click_label(&mut app, &ctx, "Files and playlists…");
    rescan(&mut app);
    assert!(app.failed.contains(&id), "{}", app.message);
    let mut output = vec![[0.; 2]; 80_001];
    let (buffered, ended) = app.audio.edit(|e| {
        // The silent mixer advances during the scan. Count from its actual position.
        let buffered = e.decks.iter().zip(&tracks).all(|(deck, track)| {
            deck.playing && deck.track.as_ref().is_some_and(|t| Arc::ptr_eq(t, track))
        });
        let remaining = (80_000. - e.decks[0].position).ceil() as usize;
        e.render(&mut output[..=remaining], 8000);
        let ended = e
            .decks
            .iter_mut()
            .all(|d| !d.playing && d.position == 80_000. && d.take_natural_end());
        (buffered, ended)
    });
    assert!(buffered && ended);
    assert!(output.iter().any(|frame| frame[0] > 0.));

    // A reappearing pathname alone cannot vindicate a changed recording.
    fs::create_dir(&drive).unwrap();
    fs::write(&source, &changed).unwrap();
    rescan(&mut app);
    assert!(app.failed.contains(&id), "{}", app.message);
    assert_eq!(fs::read(&source).unwrap(), changed);
    fs::remove_file(&source).unwrap();
    fs::remove_dir(&drive).unwrap();
    fs::rename(&offline, &drive).unwrap();
    rescan(&mut app);
    assert!(app.failed.is_empty(), "{}", app.message);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));

    // Folder search must surface missing cached tracks even with no matches.
    fs::rename(&drive, &offline).unwrap();
    app.find_moved(empty).unwrap();
    settle(&mut app);
    assert!(app.failed.contains(&id));
    assert!(app.relocation.report.as_ref().unwrap().matches.is_empty());
    drop(app);
    let saved = library::Library::open(Some(state)).unwrap();
    assert_eq!(saved.rows[id].cues, original.cues);
    assert_eq!(saved.rows[id].pcm_sha256, original.pcm_sha256);
    assert_eq!(saved.crates()[set].tracks, [1, id]);
    assert_eq!(fs::read(offline.join("opening.wav")).unwrap(), bytes);
}
