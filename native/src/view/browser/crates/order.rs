use super::*;

struct OrderTrack {
    set: usize,
    row: usize,
}

pub(super) fn order(ui: &mut Ui, app: &mut Studio, index: usize, rect: Rect) {
    let response = button(ui, rect, "crate order", "Order", ON, CTRL)
        .on_hover_text("Drag titles or use Up and Down to change saved order");
    let mut movement = None;
    Popup::from_toggle_button_response(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(398.)
        .show(|ui| {
            let c = &app.library.crates()[index];
            ui.set_width(380.);
            ui.add(
                Label::new(RichText::new(format!("Saved order · {}", c.name)).strong()).truncate(),
            );
            ui.weak("Drag to a position. Search and sorting are ignored.");
            ui.separator();
            ScrollArea::vertical()
                .max_height(232.)
                .id_salt(("order", index))
                .show_rows(ui, 28., c.tracks.len(), |ui, range| {
                    for pos in range {
                        let row = c.tracks[pos];
                        let track = &app.library.rows[row];
                        let title = table::track_name(track);
                        let (line, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
                        let name = line.with_max_x(line.right() - 110.);
                        label(ui, name, &format!("{}. {title}", pos + 1), 13., INK);
                        let title = ui
                            .interact(name, ui.id().with(("order title", row)), Sense::drag())
                            .on_hover_cursor(CursorIcon::Grab)
                            .on_hover_text(track.path.display().to_string());
                        title.dnd_set_drag_payload(OrderTrack { set: index, row });
                        if let Some(source) = drag::drop_target::<OrderTrack>(ui, &title)
                            && source.set == index
                            && source.row != row
                            && let Some(from) = c.tracks.iter().position(|&id| id == source.row)
                        {
                            movement = Some((from, pos));
                        }
                        for (direction, adjust, x) in [
                            ("Up", -1, line.right() - 104.),
                            ("Down", 1, line.right() - 50.),
                        ] {
                            if let Some(to) = pos
                                .checked_add_signed(adjust)
                                .filter(|&n| n < c.tracks.len())
                                && button(
                                    ui,
                                    r(x, line.top() + 2., 50., 24.),
                                    (direction, row),
                                    direction,
                                    INK,
                                    CTRL,
                                )
                                .clicked()
                            {
                                movement = Some((pos, to));
                            }
                        }
                    }
                });
        });
    if let Some((from, to)) = movement {
        match app.library.move_crate_track(index, from, to) {
            Ok(()) => app.mark_dirty(),
            Err(e) => app.message = e,
        }
    }
}
