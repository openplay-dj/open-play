use super::*;
use crate::{checks::recovery::settle, library::Library, profile};
use std::fs;

fn click(ctx: &Context, app: &mut Studio, label: &str) {
    let pos = minimum::find(ctx, app, label);
    minimum::click(ctx, app, pos);
}

#[test]
fn interrupted_first_save_needs_review_and_never_clobbers() {
    let dir = std::env::temp_dir().join(format!("openplay-unpublished-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let live = dir.join("library.json");
    let _lease = profile::claim(Some(&live)).unwrap();
    let pending = live.with_added_extension("123.1.tmp");
    let mut before = Library::open(Some(pending.clone())).unwrap();
    before.create_crate("Opening set").unwrap();
    before.add(dir.join("offline.wav"));
    before.set_preview(0, &[[0.25, 0.5, 0.75]], 24.);
    before.edit_row(0).cues[0] = Some(4.);
    before.save().unwrap();
    let bytes = fs::read(&pending).unwrap();
    fs::write(live.with_added_extension("123.65.tmp"), "invalid suffix").unwrap();
    fs::write(live.with_added_extension("draft.tmp"), "unrelated").unwrap();
    let current = Library::open(Some(live.clone())).unwrap();
    assert!(current.rows.is_empty());
    assert_eq!(current.interrupted_saves(), vec![pending.clone()]);
    let mut app = Studio::new(4, Some(live.clone()), false).unwrap();
    app.launch(vec![]);
    let ctx = Context::default();
    style(&ctx);
    click(&ctx, &mut app, "Review");
    settle(&mut app);
    assert_eq!(
        app.restore_summary(),
        Some((1, 1)),
        "{:?}",
        app.backup_error
    );
    assert!(!live.exists());
    click(&ctx, &mut app, "Back");
    assert!(app.restore_summary().is_none());
    assert!(!live.exists());
    click(&ctx, &mut app, "Review");
    settle(&mut app);
    fs::write(&live, b"another library").unwrap();
    click(&ctx, &mut app, "Recover library");
    assert!(
        app.backup_error
            .as_deref()
            .is_some_and(|s| s.contains("appeared"))
    );
    assert_eq!(fs::read(&live).unwrap(), b"another library");
    assert!(app.library.rows.is_empty());
    fs::remove_file(&live).unwrap();
    click(&ctx, &mut app, "Recover library");
    assert!(app.startup.is_none(), "{:?}", app.backup_error);
    assert!(app.loaded.iter().all(Option::is_none));
    drop(app);
    let restored = Library::open(Some(live)).unwrap();
    assert_eq!(restored.rows[0].cues[0], Some(4.));
    assert_eq!(restored.crates()[0].name, "Opening set");
    assert!(restored.interrupted_saves().is_empty());
    assert_eq!(fs::read(pending).unwrap(), bytes);
    assert!(!dir.join("offline.wav").exists());
    drop(_lease);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn incomplete_first_save_cannot_replace_the_library_or_consume_launch_files() {
    let dir = std::env::temp_dir().join(format!("openplay-truncated-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let live = dir.join("library.json");
    let bad = live.with_added_extension("4242.tmp");
    let song = dir.join("song.wav");
    fs::write(&bad, b"{").unwrap();
    fs::write(&song, crate::checks::recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(2, Some(live.clone()), false).unwrap();
    app.launch(vec![song.clone()]);
    let ctx = Context::default();
    style(&ctx);
    click(&ctx, &mut app, "Review");
    settle(&mut app);
    assert!(app.backup_error.is_some());
    assert!(app.restore_summary().is_none());
    assert!(app.library.rows.is_empty());
    assert!(!live.exists());
    click(&ctx, &mut app, "Back");
    click(&ctx, &mut app, "Start fresh");
    settle(&mut app);
    assert_eq!(app.loaded[0], Some(song));
    assert!(!app.audio.inspect(|e| e.decks[0].playing));
    drop(app);
    assert_eq!(fs::read(&bad).unwrap(), b"{");
    fs::remove_dir_all(dir).unwrap();
}
