use super::*;
use crate::library::Column;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn library_column_picker_changes_sort_and_restores_order() {
    let dir = std::env::temp_dir().join(format!("openplay-fields-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("prefs.json");
    let paths = ["first.wav", "last.wav", "missing-tag.wav"].map(|s| dir.join(s));
    for path in &paths {
        fs::write(path, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(paths.to_vec(), true);
    settle(&mut app);
    app.library.edit_row(0).tags.album = "Zebra".into();
    app.library.edit_row(1).tags.album = "amber".into();
    app.library.edit_row(0).tags.comment = "Opener".into();
    app.library.edit_row(1).tags.comment = "closer".into();
    app.library.edit_row(1).tags.rating = Some(2);
    app.mark_dirty();
    let ctx = Context::default();
    crate::view::style(&ctx);
    assert!(!app.library.columns.contains(Column::Rating));
    assert!(!app.library.columns.contains(Column::Comment));
    details::open(&mut app, &ctx, "first");
    click_label(&mut app, &ctx, "4/5");
    click_label(&mut app, &ctx, "Save");
    assert_eq!(app.library.rows[0].tags.rating, Some(4));
    assert_eq!(app.library.rows[0].tags.comment, "Opener");
    assert_eq!(fs::read(&paths[0]).unwrap(), fixture_wav());
    for name in [
        "Library ▾",
        "Columns…",
        "ALBUM",
        "Left",
        "ARTIST",
        "PLAYS",
        "TYPE",
        "RATING",
        "COMMENT",
        "Done",
    ] {
        click_label(&mut app, &ctx, name);
    }
    assert_eq!(
        app.library.columns.visible(),
        &[
            Column::Bpm,
            Column::Key,
            Column::Album,
            Column::Length,
            Column::Artist,
            Column::Plays,
            Column::Type,
            Column::Rating,
            Column::Comment,
        ]
    );
    let above = |app: &mut Studio, a, b| {
        assert!(
            text_position(app, &ctx, a).y < text_position(app, &ctx, b).y,
            "{a} should precede {b}"
        )
    };
    click_label(&mut app, &ctx, "ALBUM");
    above(&mut app, "last", "first");
    click_label(&mut app, &ctx, "ALBUM ↑");
    above(&mut app, "first", "last");
    above(&mut app, "last", "missing-tag");
    click_label(&mut app, &ctx, "RATING");
    above(&mut app, "2/5", "4/5");
    click_label(&mut app, &ctx, "RATING ↑");
    above(&mut app, "first", "last");
    above(&mut app, "last", "missing-tag");
    click_label(&mut app, &ctx, "COMMENT");
    above(&mut app, "closer", "Opener");
    above(&mut app, "first", "missing-tag");
    click_label(&mut app, &ctx, "COMMENT ↑");
    above(&mut app, "Opener", "closer");
    above(&mut app, "last", "missing-tag");
    click_label(&mut app, &ctx, "PLAYS");
    app.act(0, engine::Deck::toggle);
    above(&mut app, "last", "first");
    app.stop_all();
    let order = app.library.columns.clone();
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    assert_eq!(app.library.columns, order);
    assert_eq!(app.library.rows[1].tags.comment, "closer");
    assert_eq!(app.library.rows[0].tags.rating, Some(4));
    assert!(app.library.rows.iter().all(|row| !row.overview.is_empty()));
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(970., 700.));
    let out = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    let mut prev = 0.;
    for name in [
        "Prepare",
        "History",
        "TRACK",
        "BPM",
        "KEY",
        "ALBUM",
        "LENGTH",
        "ARTIST",
        "PLAYS",
        "TYPE",
        "RATING",
        "COMMENT",
        "Autoplay off",
    ] {
        let bounds = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {name}"));
        assert!(
            bounds.left() >= prev,
            "{name} overlaps previous header at {prev} {bounds:?}"
        );
        prev = bounds.right();
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
