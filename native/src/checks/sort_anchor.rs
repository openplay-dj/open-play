use super::*;
use recovery::click_label;

#[test]
fn sort_anchor_keeps_selected_title_on_screen_in_large_library() {
    let mut app = Studio::new(4, None, false).unwrap();
    // This first row sorts to the opposite end of the collection.
    let first = app.library.add("zulu-selected.wav".into());
    for i in 0..10_000 {
        app.library.add(format!("library-{i:05}.wav").into());
    }
    let ctx = Context::default();
    view::style(&ctx);
    click_label(&mut app, &ctx, "zulu-selected");
    click_label(&mut app, &ctx, "TRACK");
    frame(&mut app, &ctx, vec![]);
    let selected = text_position(&mut app, &ctx, "zulu-selected");
    assert!(selected.y > text_position(&mut app, &ctx, "TRACK ↑").y && selected.y < 900.);
    click_label(&mut app, &ctx, "TRACK ↑");
    frame(&mut app, &ctx, vec![]);
    assert!(text_position(&mut app, &ctx, "zulu-selected").y < 900.);
    let events = [true, false].map(|pressed| Event::Key {
        key: egui::Key::P,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });
    frame(&mut app, &ctx, events.into());
    assert_eq!(app.library.prepared(), &[first]);
    assert!(!app.audible);
}
