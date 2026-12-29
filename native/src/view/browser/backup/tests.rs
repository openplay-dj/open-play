use super::*;

fn frame(app: &mut Studio, ctx: &Context, events: Vec<Event>) -> FullOutput {
    ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
            events,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    )
}

fn click(app: &mut Studio, ctx: &Context, label: &str) {
    frame(app, ctx, vec![]);
    let result = frame(app, ctx, vec![]);
    let pos = result
        .shapes
        .iter()
        .rev()
        .find_map(|shape| match &shape.shape {
            Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"));
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn backup_confirmation_preserves_cancel_and_applies_explicitly() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    crate::view::style(&ctx);
    let backup = std::env::temp_dir().join(format!("openplay-confirm-{}.json", std::process::id()));
    app.library.create_crate("Opening").unwrap();
    app.export_backup(backup.clone()).unwrap();
    app.library.rename_crate(0, "Existing").unwrap();
    app.search = "original".into();
    app.stage_restore(backup.clone()).unwrap();
    click(&mut app, &ctx, "Cancel");
    assert!(app.restore_summary().is_none());
    assert_eq!(app.library.crates()[0].name, "Existing");
    assert_eq!(app.search, "original");
    app.stage_restore(backup.clone()).unwrap();
    std::fs::remove_file(backup).unwrap();
    click(&mut app, &ctx, "Replace library");
    assert!(app.restore_summary().is_none());
    assert_eq!(app.library.crates()[0].name, "Opening");
    assert!(app.search.is_empty());
    assert!(!app.audible);
}
