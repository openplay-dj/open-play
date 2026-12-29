use super::*;
use crate::library::Column;
use recovery::click_label;
use std::{fs, path::PathBuf};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn expect_order(app: &mut Studio, ctx: &Context, titles: [&str; 3]) {
    let y = titles.map(|title| text_position(app, ctx, title).y);
    assert!(
        y[0] < y[1] && y[1] < y[2],
        "expected {titles:?}, got y={y:?}"
    );
}

#[test]
fn global_sort_reopens_without_leaking_into_manual_crates_or_reviving_hidden_fields() {
    let dir = std::env::temp_dir().join(format!("openplay-sort-memory-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Temp(dir);
    let open = || {
        let app = Studio::new(4, Some(dir.0.join("library.json")), false).unwrap();
        assert!(!app.audible);
        let ctx = Context::default();
        view::style(&ctx);
        (app, ctx)
    };
    let (mut app, ctx) = open();
    let previews = [[[1., 0., 0.]], [[0., 1., 0.]], [[0., 0., 1.]]];
    for (name, bpm) in [("middle", 120.), ("fast", 130.), ("slow", 110.)] {
        let i = app.library.add(dir.0.join(format!("{name}.wav")));
        app.library.edit_row(i).bpm = Some(bpm);
        app.library.set_preview(i, &previews[i], 180.);
    }
    let set = app.library.create_crate("Opening").unwrap();
    app.library.append_tracks(set, vec![2, 1, 0]).unwrap();
    app.mark_dirty();
    settle_writer(&mut app);
    assert!(app.save_error.is_none());

    let insertion = ["middle", "fast", "slow"];
    let descending = ["fast", "middle", "slow"];
    let manual = ["slow", "fast", "middle"];
    let check_library = |app: &Studio| {
        assert_eq!(app.library.crates()[set].tracks, [2, 1, 0]);
        assert_eq!(app.library.rows.len(), previews.len());
        assert!(!app.library.hide_library_waves);
        for (row, preview) in app.library.rows.iter().zip(&previews) {
            assert!(row.matches_preview(preview));
        }
    };
    expect_order(&mut app, &ctx, insertion);
    click_label(&mut app, &ctx, "BPM");
    click_label(&mut app, &ctx, "BPM ↑");
    expect_order(&mut app, &ctx, descending);
    click_label(&mut app, &ctx, "Opening");
    expect_order(&mut app, &ctx, manual);
    click_label(&mut app, &ctx, "BPM");
    expect_order(&mut app, &ctx, ["slow", "middle", "fast"]);
    settle_writer(&mut app);
    assert!(app.save_error.is_none());
    drop(app);

    let (mut app, ctx) = open();
    expect_order(&mut app, &ctx, descending);
    check_library(&app);
    click_label(&mut app, &ctx, "Opening");
    expect_order(&mut app, &ctx, manual);
    // Stay inside the crate while hiding and restoring the global sort field.
    for visible in [false, true] {
        for label in ["Library ▾", "Columns…", "BPM", "Done"] {
            click_label(&mut app, &ctx, label);
        }
        assert_eq!(app.library.columns.contains(Column::Bpm), visible);
        expect_order(&mut app, &ctx, manual);
    }
    click_label(&mut app, &ctx, "All tracks");
    expect_order(&mut app, &ctx, insertion);
    settle_writer(&mut app);
    assert!(app.save_error.is_none());
    drop(app);

    let (mut app, ctx) = open();
    assert!(app.library.columns.contains(Column::Bpm));
    expect_order(&mut app, &ctx, insertion);
    click_label(&mut app, &ctx, "Opening");
    expect_order(&mut app, &ctx, manual);
    check_library(&app);
}
