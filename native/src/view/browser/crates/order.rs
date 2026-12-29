use super::*;

pub(super) fn order(ui: &mut Ui, app: &mut Studio, index: usize, rect: Rect) {
    let response = button(ui, rect, "crate order", "Order", ON, CTRL)
        .on_hover_text("Move tracks up or down in the saved crate order");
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
            ui.weak("This list ignores search and column sorting.");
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
                        ui.interact(name, ui.id().with(("order title", row)), Sense::hover())
                            .on_hover_text(track.path.display().to_string());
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
