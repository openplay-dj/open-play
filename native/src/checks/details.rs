use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

pub(super) fn open(app: &mut Studio, ctx: &Context, title: &str) {
    frame(app, ctx, vec![]);
    let from = text_position(app, ctx, title);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(from),
                Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    click_label(app, ctx, "Track details…");
    frame(app, ctx, vec![]);
    text_position(app, ctx, "Track details");
}

#[test]
fn track_details_survive_reload_and_reset_without_tagging_source() {
    let dir = std::env::temp_dir().join(format!("openplay-details-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("session.json");
    let song = dir.join("untitled.wav");
    let bytes = fixture_wav();
    fs::write(&song, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![song.clone(); 4], true);
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    let row_y = text_position(&mut app, &ctx, "untitled").y;
    open(&mut app, &ctx, "untitled");
    frame(&mut app, &ctx, vec![Event::Text("Late set".into())]);
    let comment = text_position(&mut app, &ctx, "Comment");
    click(&mut app, &ctx, comment.x, comment.y + 23.);
    frame(&mut app, &ctx, vec![Event::Text("  Puente suave  ".into())]);
    click_label(&mut app, &ctx, "Save");
    assert_eq!(app.library.rows[0].tags.title(), "Late set");
    assert_eq!(app.library.rows[0].tags.comment, "Puente suave");
    app.search = "late PUENTE type:wav".into();
    assert_eq!(text_position(&mut app, &ctx, "Late set").y, row_y);
    drop(app);
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.restore_session();
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    assert_eq!(app.library.rows[0].tags.title(), "Late set");
    assert_eq!(app.library.rows[0].tags.comment, "Puente suave");
    let backup = dir.join("backup.json");
    app.export_backup(backup.clone()).unwrap();
    let restored = library::Library::read_backup(&backup).unwrap();
    assert_eq!(restored.rows[0].tags.comment, "Puente suave");
    let invalid = fs::read_to_string(&backup)
        .unwrap()
        .replace("Puente suave", &"x".repeat(513));
    fs::write(&backup, invalid).unwrap();
    assert!(library::Library::read_backup(&backup).is_err());
    open(&mut app, &ctx, "Late set");
    click_label(&mut app, &ctx, "Reset to embedded");
    click_label(&mut app, &ctx, "Clear comment");
    click_label(&mut app, &ctx, "Cancel");
    assert_eq!(app.library.rows[0].tags.comment, "Puente suave");
    assert_eq!(app.library.rows[0].tags.title(), "Late set");
    open(&mut app, &ctx, "Late set");
    click_label(&mut app, &ctx, "Reset to embedded");
    click_label(&mut app, &ctx, "Save");
    assert_eq!(app.library.rows[0].tags.title(), "");
    assert_eq!(app.library.rows[0].tags.comment, "Puente suave");
    open(&mut app, &ctx, "untitled");
    click_label(&mut app, &ctx, "Clear comment");
    click_label(&mut app, &ctx, "Save");
    text_position(&mut app, &ctx, "untitled");
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&song)));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert!(!app.library.rows[0].overview.is_empty());
    drop(app);
    assert!(
        library::Library::open(Some(file)).unwrap().rows[0]
            .tags
            .comment
            .is_empty()
    );
    assert_eq!(fs::read(&song).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires four local OPEN_PLAY_TEST_TRACKS with embedded artwork"]
fn local_artwork_survives_offline_backup() {
    let tracks: Vec<_> =
        std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap()).collect();
    assert_eq!(tracks.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(tracks, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(app.loaded.iter().all(Option::is_some));
    assert!(!app.audible);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    let covers = app
        .library
        .rows
        .iter()
        .filter(|r| r.tags.cover.is_some())
        .count();
    println!("{covers} of 4 loaded rows have embedded covers");
    assert_eq!(covers, 4);
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    let ctx = Context::default();
    view::style(&ctx);
    let out = frame(&mut app, &ctx, vec![]);
    let size = [media::artwork::SIDE; 2];
    let ids: Vec<_> = out
        .textures_delta
        .set
        .iter()
        .filter(|(_, t)| t.image.size() == size)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(ids.len(), 4);
    for id in ids {
        let painted = out
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape,egui::Shape::Mesh(m) if m.texture_id==id))
            .count();
        assert!(
            painted >= 2,
            "each thumbnail should appear on the deck and in the library, found {painted}"
        );
    }
    let next = frame(&mut app, &ctx, vec![]);
    assert!(
        !next
            .textures_delta
            .set
            .iter()
            .any(|(_, t)| t.image.size() == size)
    );
    let path = std::env::temp_dir().join(format!("openplay-art-{}.json", std::process::id()));
    app.export_backup(path.clone()).unwrap();
    let backup = crate::library::Library::read_backup(&path).unwrap();
    fs::remove_file(path).unwrap();
    for (row, copy) in app.library.rows.iter().zip(&backup.rows) {
        assert_eq!(row.tags, copy.tags);
    }
}
