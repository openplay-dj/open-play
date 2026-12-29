use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn missing_crate_drop_cannot_attach_to_a_pending_playlist() {
    let dir = std::env::temp_dir().join(format!("openplay-stale-drop-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let playlist = dir.join("Opening.m3u8");
    fs::write(&playlist, "#EXTM3U\nintro.wav\n").unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.preparation_paused = true;
    let stale = app.library.create_crate("Old").unwrap();
    app.edit_crate_order(stale, studio::CrateEdit::Remove)
        .unwrap();
    app.import_drop(vec![playlist], studio::Destination::NewCrates);
    app.import_drop(
        vec![dir.join("stray.wav")],
        studio::Destination::Existing(stale),
    );
    let rejection = app.message.clone();
    settle(&mut app);
    fs::remove_dir_all(&dir).unwrap();

    assert_eq!(app.library.crates().len(), 1);
    assert_eq!(app.library.crates()[stale].name, "Opening");
    assert_eq!(app.library.crates()[stale].tracks, [0]);
    assert_eq!(app.library.index(&dir.join("intro.wav")), Some(0));
    assert_eq!(app.library.index(&dir.join("stray.wav")), None);
    assert!(rejection.contains("crate is missing"), "{rejection}");
}

#[test]
fn crate_picker_moves_confirms_and_keeps_music_on_disk() {
    let root = std::env::temp_dir().join(format!("openplay-manage-crate-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("state.json");
    let track = root.join("intro.wav");
    let bytes = fixture_wav();
    fs::write(&track, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let target = app.library.create_crate("Opening").unwrap();
    app.library.create_crate("Middle").unwrap();
    app.library.create_crate("Closing").unwrap();
    app.import_drop(vec![track.clone()], studio::Destination::Existing(target));
    assert!(
        app.edit_crate_order(target, studio::CrateEdit::MoveTo(1))
            .is_err()
    );
    assert!(
        app.edit_crate_order(target, studio::CrateEdit::Remove)
            .is_err()
    );
    settle(&mut app);
    assert_eq!(app.library.crates()[0].tracks, [0]);
    app.request(0, 3);
    settle(&mut app);
    app.act(3, engine::Deck::toggle);
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    hit(&mut app, "Opening");
    hit(&mut app, "▾");
    hit(&mut app, "Move down");
    assert_eq!(app.library.crates()[1].name, "Opening");
    hit(&mut app, "▾");
    hit(&mut app, "Remove…");
    hit(&mut app, "Cancel");
    assert_eq!(app.library.crates().len(), 3);
    hit(&mut app, "▾");
    hit(&mut app, "Closing · 0");
    hit(&mut app, "▾");
    hit(&mut app, "Move up");
    hit(&mut app, "▾");
    hit(&mut app, "Move up");
    assert_eq!(app.library.crates()[0].name, "Closing");
    hit(&mut app, "▾");
    hit(&mut app, "Opening · 1");
    hit(&mut app, "▾");
    hit(&mut app, "Remove…");
    hit(&mut app, "Remove crate");
    assert!(app.audio.edit(|e| e.decks[3].playing));
    assert_eq!(app.loaded[3].as_ref(), Some(&track));
    text_position(&mut app, &ctx, "intro");
    app.stop_all();
    drop(app);
    let saved = library::Library::open(Some(file)).unwrap();
    assert_eq!(saved.crates().len(), 2);
    assert_eq!(saved.crates()[0].name, "Closing");
    assert_eq!(saved.crates()[1].name, "Middle");
    assert_eq!(saved.index(&track), Some(0));
    assert!(!saved.rows[0].overview.is_empty());
    assert_eq!(fs::read(track).unwrap(), bytes);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn crate_favorites_open_the_same_crate_without_moving_it() {
    let dir = std::env::temp_dir().join(format!("openplay-favorites-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("state.json");
    let backup = dir.join("backup.json");
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let first = app.library.create_crate("Opening").unwrap();
    let last = app.library.create_crate("Closing").unwrap();
    let track = app.library.add(dir.join("finale.wav"));
    app.library.toggle_member(last, track).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    hit(&mut app, "▾");
    hit(&mut app, "Closing · 1");
    hit(&mut app, "▾");
    hit(&mut app, "Favorite");
    assert!(app.library.crates()[last].favorite);
    assert_eq!(app.library.crates()[first].name, "Opening");
    text_position(&mut app, &ctx, "finale");
    hit(&mut app, "▾");
    hit(&mut app, "Opening · 0");
    hit(&mut app, "▾");
    let shortcut = text_position(&mut app, &ctx, "Favorite · Closing · 1");
    assert!(shortcut.y < text_position(&mut app, &ctx, "Opening · 0").y);
    hit(&mut app, "Favorite · Closing · 1");
    text_position(&mut app, &ctx, "finale");
    app.library.export_backup(&backup).unwrap();
    let saved = library::Library::read_backup(&backup).unwrap();
    assert!(saved.crates()[last].favorite);
    assert_eq!(saved.crates()[last].tracks, [track]);
    drop(app);
    let mut resumed = Studio::new(4, Some(file.clone()), false).unwrap();
    assert!(resumed.library.crates()[last].favorite);
    hit(&mut resumed, "▾");
    hit(&mut resumed, "Favorite · Closing · 1");
    hit(&mut resumed, "▾");
    hit(&mut resumed, "Favorite");
    assert!(!resumed.library.crates()[last].favorite);
    assert_eq!(resumed.library.crates()[last].tracks, [track]);
    assert!(resumed.loaded.iter().all(Option::is_none));
    drop(resumed);
    assert!(!library::Library::open(Some(file)).unwrap().crates()[last].favorite);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn crate_color_tag_tracks_the_crate_through_move_and_reopen() {
    let dir = std::env::temp_dir().join(format!("openplay-crate-color-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("state.json");
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.library.create_crate("Opening").unwrap();
    app.library.create_crate("Closing").unwrap();
    let row = app.library.add(dir.join("intro.wav"));
    app.library.toggle_member(0, row).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    hit(&mut app, "Opening");
    hit(&mut app, "▾");
    hit(&mut app, "Custom…");
    hit(&mut app, "Cancel");
    assert_eq!(app.library.crates()[0].color, None);
    hit(&mut app, "▾");
    hit(&mut app, "Custom…");
    hit(&mut app, "Apply color");
    assert!(app.library.crates()[0].color.is_some());
    hit(&mut app, "▾");
    hit(&mut app, "D");
    let tag = app.library.crates()[0].color.unwrap();
    let [red, green, blue] = tag;
    let swatch = egui::Color32::from_rgb(red, green, blue);
    assert!(frame(&mut app, &ctx, vec![]).shapes.iter().any(|s| {
        matches!(&s.shape, egui::Shape::Rect(r) if r.fill == swatch && r.rect.width() == 3.)
    }));
    hit(&mut app, "▾");
    hit(&mut app, "Move down");
    drop(app);
    let mut resumed = Studio::new(4, Some(file.clone()), false).unwrap();
    assert_eq!(resumed.library.crates()[1].color, Some(tag));
    assert_eq!(resumed.library.crates()[0].color, None);
    hit(&mut resumed, "▾");
    hit(&mut resumed, "Opening · 1");
    hit(&mut resumed, "▾");
    hit(&mut resumed, "Clear");
    assert_eq!(resumed.library.crates()[1].tracks, [row]);
    assert!(resumed.loaded.iter().all(Option::is_none));
    drop(resumed);
    assert_eq!(
        library::Library::open(Some(file)).unwrap().crates()[1].color,
        None
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn moving_active_crate_keeps_temporary_track_order() {
    let mut app = Studio::new(4, None, false).unwrap();
    let opening = app.library.create_crate("Opening").unwrap();
    app.library.create_crate("Closing").unwrap();
    for (name, bpm) in [("fast", 130.), ("slow", 110.), ("middle", 120.)] {
        let row = app.library.add(format!("{name}.wav").into());
        app.library.edit_row(row).bpm = Some(bpm);
    }
    app.library.append_tracks(opening, vec![0, 1, 2]).unwrap();
    app.mark_dirty();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    let bpm_order = |app: &mut Studio| {
        let [slow, middle, fast] =
            ["slow", "middle", "fast"].map(|s| text_position(app, &ctx, s).y);
        slow < middle && middle < fast
    };
    hit(&mut app, "Opening");
    hit(&mut app, "BPM");
    assert!(bpm_order(&mut app));
    hit(&mut app, "▾");
    hit(&mut app, "Move down");
    assert_eq!(app.library.crates()[1].name, "Opening");
    assert!(
        bpm_order(&mut app),
        "moving the crate reset its temporary sort"
    );
    assert_eq!(app.library.crates()[1].tracks, [0, 1, 2]);
    assert!(app.library.track_sort.is_none());
    hit(&mut app, "All tracks");
    hit(&mut app, "Opening");
    assert!(text_position(&mut app, &ctx, "fast").y < text_position(&mut app, &ctx, "slow").y);
}
