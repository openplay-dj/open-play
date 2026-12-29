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

#[test]
fn library_genre_year_added_sort_and_reopen() {
    let dir = std::env::temp_dir().join(format!("openplay-tags-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("prefs.json");
    let paths = ["red.wav", "blue.wav", "blank.wav"].map(|s| dir.join(s));
    for path in &paths {
        fs::write(path, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(paths.to_vec(), true);
    settle(&mut app);
    assert!(!app.audible);
    let red = app.library.edit_row(0);
    red.tags.genre = "Ambient".into();
    red.tags.library_genre = "Techno".into();
    red.tags.year = Some(1998);
    red.added = Some("2025-01-01".into());
    let blue = app.library.edit_row(1);
    blue.tags.genre = "house".into();
    blue.tags.year = Some(2007);
    blue.added = Some("2024-12-31".into());
    app.library.edit_row(2).added = None;
    app.mark_dirty();
    let previews = app
        .library
        .rows
        .iter()
        .map(|r| r.overview.clone())
        .collect::<Vec<_>>();
    let ctx = Context::default();
    crate::view::style(&ctx);
    for label in ["Library ▾", "Columns…", "GENRE", "YEAR", "ADDED", "Done"] {
        click_label(&mut app, &ctx, label);
    }
    let order = app.library.columns.clone();
    assert_eq!(
        order.visible(),
        &[
            Column::Bpm,
            Column::Key,
            Column::Length,
            Column::Genre,
            Column::Year,
            Column::Added
        ]
    );
    for (field, first, last) in [
        ("GENRE", "blue", "red"),
        ("YEAR", "red", "blue"),
        ("ADDED", "blue", "red"),
    ] {
        for (label, a, b) in [
            (field.to_owned(), first, last),
            (format!("{field} ↑"), last, first),
        ] {
            click_label(&mut app, &ctx, &label);
            let mut y = |name| text_position(&mut app, &ctx, name).y;
            assert!(
                y(a) < y(b) && y(b) < y("blank"),
                "{label}: expected {a}, {b}, blank"
            );
        }
    }
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    assert_eq!(app.library.columns, order);
    let ctx = Context::default();
    crate::view::style(&ctx);
    let red_y = text_position(&mut app, &ctx, "red").y;
    for value in ["Techno", "1998", "2025-01-01"] {
        let y = text_position(&mut app, &ctx, value).y;
        assert!((y - red_y).abs() < 5., "{value} on the wrong row");
    }
    assert_eq!(app.library.rows.len(), previews.len());
    for (row, prior) in app.library.rows.iter().zip(previews) {
        assert!(row.matches_preview(&prior));
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setlist_sorts_do_not_cross_prepare_and_history() {
    let mut app = Studio::new(4, None, false).unwrap();
    for (name, bpm) in [("middle", 120.), ("fast", 130.), ("slow", 110.)] {
        let i = app.library.add(format!("{name}.wav").into());
        app.library.edit_row(i).bpm = Some(bpm);
        assert!(app.library.add_to_prepare(i));
    }
    for row in [0, 2, 1] {
        assert!(app.library.record_play(row, 0, true));
    }
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, name| click_label(app, &ctx, name);
    let order = |app: &mut Studio, titles: [&str; 3]| {
        let y = titles.map(|title| text_position(app, &ctx, title).y);
        assert!(y[0] < y[1] && y[1] < y[2], "expected {titles:?}, y={y:?}");
    };
    click(&mut app, "Prepare");
    click(&mut app, "BPM");
    order(&mut app, ["slow", "middle", "fast"]);
    click(&mut app, "History");
    order(&mut app, ["fast", "slow", "middle"]);
    click(&mut app, "BPM");
    click(&mut app, "BPM ↑");
    order(&mut app, ["fast", "middle", "slow"]);
    click(&mut app, "Prepare");
    order(&mut app, ["middle", "fast", "slow"]);
    assert_eq!(app.library.prepared(), [0, 1, 2]);
    assert!(!app.audible);
}

mod pages;
