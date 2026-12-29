use super::*;
use recovery::click_label;
use std::fs;

#[test]
fn crate_rename_tracks_original_during_show_in_crate() {
    let dir = std::env::temp_dir().join(format!("openplay-rename-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("state.json");
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let opening = app.library.create_crate("Opening").unwrap();
    let closing = app.library.create_crate("Closing").unwrap();
    let shared = app.library.add(dir.join("shared.wav"));
    let other = app.library.add(dir.join("finale.wav"));
    app.library.append_tracks(opening, vec![shared]).unwrap();
    app.library
        .append_tracks(closing, vec![shared, other])
        .unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    click_label(&mut app, &ctx, "Opening");
    click_label(&mut app, &ctx, "Rename");
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("Set".into())]);
    let pos = text_position(&mut app, &ctx, "shared");
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    click_label(&mut app, &ctx, "Closing");
    text_position(&mut app, &ctx, "finale");
    click_label(&mut app, &ctx, "Save");
    assert!(!app.audible);
    drop(app);
    let saved = library::Library::open(Some(file)).unwrap();
    fs::remove_dir_all(dir).unwrap();
    let crates = saved.crates();
    assert!(crates[opening].name.contains("Set"));
    assert_eq!(crates[closing].name, "Closing");
    assert_eq!(crates[opening].tracks, [shared]);
    assert_eq!(crates[closing].tracks, [shared, other]);
}
