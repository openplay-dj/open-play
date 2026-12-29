use super::*;
use egui::{Modifiers, PointerButton};

#[test]
fn saved_loop_overwrite_follows_chronological_slot_and_retains_labels() {
    let (mut app, _) = setup("overwrite");
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(0);
    app.library.chronological_pads = true;
    let red = Some([255, 0, 0]);
    let blue = Some([0, 0, 255]);
    let row = app.library.edit_row(0);
    row.loops[0] = Some([2., 4.]);
    row.loops[3] = Some([2.005, 5.]);
    row.set_pad_label(true, 0, "A", red).unwrap();
    row.set_pad_label(true, 3, "B", blue).unwrap();
    let hit = |app: &mut Studio, name: &str| recovery::click_label(app, &ctx, name);
    hit(&mut app, "L1 · A");
    app.edit_loop(0, |deck| deck.adjust_loop(true, 0.01));
    hit(&mut app, "Save L1");
    let row = &app.library.rows[0];
    assert_eq!(row.loops[0], Some([2.01, 4.]));
    assert_eq!(row.loops[3], Some([2.005, 5.]));
    assert_eq!(row.pad_order(true, true)[..2], [3, 0]);
    assert_eq!(row.pad_label(true, 0), ("A", red));
    assert_eq!(row.pad_label(true, 3), ("B", blue));
    text_position(&mut app, &ctx, "Save L2");

    let pos = text_position(&mut app, &ctx, "L1 · B");
    for pressed in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers: Modifiers::SHIFT,
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::SHIFT,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    }
    text_position(&mut app, &ctx, "Save L1");
    hit(&mut app, "Exit loop");
    hit(&mut app, "L2");
    assert!(app.audio.edit(|e| {
        e.decks
            .iter()
            .all(|d| !d.playing && d.loop_range().is_none())
    }));
    let file = std::env::temp_dir().join(format!("openplay-loop-{}.json", std::process::id()));
    app.library.export_backup(&file).unwrap();
    let saved = library::Library::read_backup(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    let row = &saved.rows[0];
    assert_eq!(row.loops[0], Some([2.01, 4.]));
    assert_eq!(row.loops[1], row.loops[0]);
    assert_eq!(row.loops[3], None);
    assert_eq!(row.pad_label(true, 0), ("A", red));
    assert_eq!(row.pad_label(true, 1), ("", None));
    assert_eq!(row.pad_label(true, 3), ("", None));
}
