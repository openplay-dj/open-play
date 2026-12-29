use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::{fs, path::PathBuf};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn duplicate_review(app: &mut Studio) -> Context {
    let ctx = Context::default();
    view::style(&ctx);
    for label in ["Library ▾", "Files and playlists…", "Find duplicate names"] {
        click_label(app, &ctx, label);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let tab = "Same audio (2)";
    while !frame(app, &ctx, vec![])
        .shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == tab))
    {
        assert!(
            Instant::now() < deadline,
            "Missing duplicate review tab {tab}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    click_label(app, &ctx, tab);
    ctx
}

#[test]
fn duplicate_fallback_reopens_and_undo_preserves_both_rows() {
    let dir = std::env::temp_dir().join(format!("openplay-alternate-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Temp(dir);
    let original = dir.0.join("original.wav");
    let moved = dir.0.join("moved.wav");
    let safe = dir.0.join("safe.wav");
    let state = dir.0.join("library.json");
    let bytes = fixture_wav();
    fs::write(&original, &bytes).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    assert!(!app.audible);
    app.import(vec![original.clone()], false);
    settle(&mut app);
    app.library.edit_row(0).cues[0] = Some(3.5);
    app.library.edit_row(0).tags.album = "Original release".into();
    fs::rename(&original, &moved).unwrap();
    app.request(0, 3);
    settle(&mut app);
    assert!(app.failed.contains(&0) && app.loaded[3].is_none());
    app.import(vec![moved.clone()], false);
    settle(&mut app);
    app.library.edit_row(1).cues[0] = Some(1.25);
    app.library.edit_row(1).tags.album = "Reissue".into();
    app.library.play_from_first_cue = true;
    let set = app.library.create_crate("Opening").unwrap();
    app.library.append_tracks(set, vec![1, 0]).unwrap();
    app.mark_dirty();
    let cached = app.library.rows[0].clone();
    assert!(cached.pcm_sha256.is_some() && !cached.overview.is_empty());
    let check_rows = |lib: &library::Library, alternate: Option<usize>| {
        assert_eq!(lib.rows.len(), 2);
        assert_eq!(lib.rows[0].alternate, alternate);
        assert_eq!(lib.rows[1].alternate, None);
        assert_eq!(lib.rows[0].path, original);
        assert_eq!(lib.rows[1].path, moved);
        assert_eq!(lib.rows[0].cues[0], Some(3.5));
        assert_eq!(lib.rows[1].cues[0], Some(1.25));
        assert_eq!(lib.rows[0].tags.album, "Original release");
        assert_eq!(lib.rows[1].tags.album, "Reissue");
        assert_eq!(lib.crates()[set].tracks, [1, 0]);
        for row in &lib.rows {
            assert_eq!(row.pcm_sha256, cached.pcm_sha256);
            assert!(row.matches_preview(&cached.overview));
        }
    };
    check_rows(&app.library, None);
    app.use_alternate(0, 1).unwrap();
    app.relocation.cancel();
    settle(&mut app);
    check_rows(&app.library, None);
    let ctx = duplicate_review(&mut app);
    for label in ["Fallback for #1", "Choose #2"] {
        click_label(&mut app, &ctx, label);
    }
    check_rows(&app.library, None);
    click_label(&mut app, &ctx, "Confirm fallback");
    settle(&mut app);
    check_rows(&app.library, Some(1));
    app.rescan_library().unwrap();
    settle(&mut app);
    assert!(!app.failed.contains(&0));
    let load_original = |app: &mut Studio| {
        app.request(0, 3);
        settle(app);
        assert_eq!(app.loaded[3].as_ref(), Some(&original), "{}", app.message);
        assert_eq!(app.timing_row(3), Some(0));
        let deck = app
            .audio
            .edit(|e| (e.decks[3].playing, e.decks[3].position));
        assert_eq!(deck, (false, 3.5 * 8000.));
        assert!(!app.audible);
    };
    load_original(&mut app);
    app.save();
    settle_writer(&mut app);
    assert!(app.save_error.is_none());
    drop(app);

    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    check_rows(&app.library, Some(1));
    load_original(&mut app);
    app.unload(3);
    // Keep the real recording intact while a different file occupies its path.
    fs::rename(&moved, &safe).unwrap();
    let mut changed = bytes.clone();
    changed[44 + 128] ^= 1;
    fs::write(&moved, &changed).unwrap();
    // A changed fallback must fail even if the cached preview still matches.
    app.request(0, 3);
    settle(&mut app);

    assert!(app.loaded[3].is_none() && app.failed.contains(&0));
    check_rows(&app.library, Some(1));
    assert_eq!(fs::read(&moved).unwrap(), changed);
    fs::remove_file(&moved).unwrap();
    fs::rename(&safe, &moved).unwrap();
    // A wrong file back at the original path must not be hidden by a valid fallback.
    fs::write(&original, &changed).unwrap();
    app.request(0, 3);
    settle(&mut app);
    assert!(app.loaded[3].is_none() && app.failed.contains(&0));
    fs::remove_file(&original).unwrap();
    load_original(&mut app);
    app.unload(3);
    let ctx = duplicate_review(&mut app);
    click_label(&mut app, &ctx, "Undo #1");
    settle(&mut app);
    check_rows(&app.library, None);
    app.request(0, 3);
    settle(&mut app);
    assert!(app.loaded[3].is_none() && app.failed.contains(&0));
    app.save();
    settle_writer(&mut app);
    assert!(app.save_error.is_none());
    drop(app);
    check_rows(&library::Library::open(Some(state)).unwrap(), None);
    assert!(!original.exists());
    assert_eq!(fs::read(&moved).unwrap(), bytes);
}
