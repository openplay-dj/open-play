use super::*;

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))
}

fn draw(ctx: &Context, app: &mut Studio, events: Vec<Event>) -> FullOutput {
    ctx.run(
        RawInput {
            screen_rect: Some(screen()),
            events,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    )
}
pub(super) fn find(ctx: &Context, app: &mut Studio, name: &str) -> Pos2 {
    draw(ctx, app, vec![]);
    draw(ctx, app, vec![])
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            Shape::Text(t) if t.galley.text() == name => {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                assert!(screen().contains_rect(bounds), "{name} outside screen");
                Some(bounds.center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {name}"))
}
pub(super) fn click(ctx: &Context, app: &mut Studio, pos: Pos2) {
    for pressed in [true, false] {
        draw(
            ctx,
            app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}
