use super::*;

pub(in crate::view::browser) fn header(
    ui: &mut Ui,
    rect: Rect,
    app: &mut Studio,
    browse: &mut crates::Browse,
    layout: &columns::Layout,
) -> Rows {
    let mut view = View::current(ui, app, browse);
    let mut sort = view.sort;
    let end = rect.right();
    let x = rect.left() + 14.;
    let y = rect.center().y;

    if !layout.compact && !app.library.hide_library_waves {
        text(ui, pos2(x, y), Align2::LEFT_CENTER, "PREVIEW", 11., SUB);
    }
    if browse.list.is_none() && !app.library.crates().is_empty() {
        text(
            ui,
            pos2(end - 322., y),
            Align2::LEFT_CENTER,
            "CRATE",
            11.,
            SUB,
        );
    }
    text(
        ui,
        pos2(end - 96., y),
        Align2::LEFT_CENTER,
        "LOAD DECK",
        11.,
        SUB,
    );
    if sort.is_some() {
        let (width, caption) = if layout.compact {
            (34., "↺")
        } else {
            (102., "Reset sort")
        };
        let reset = button(
            ui,
            r(x + 190. - width, rect.top(), width, 24.),
            "reset order",
            caption,
            ON,
            CTRL,
        );
        reset.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Reset sort"));
        if reset.on_hover_text("Reset sort").clicked() {
            sort = None;
        }
    }
    let mut track = layout.track_heading();
    if !layout.compact && app.library.hide_library_waves {
        track = track.with_min_x(x).with_max_x(x + 80.);
    }
    for (col, bounds) in std::iter::once((Column::Track, track)).chain(layout.cells()) {
        let name = col.heading();
        let cell = bounds.translate(vec2(-4., 0.));
        let response = ui.interact(cell, view.id.with(col), Sense::click());
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, format!("Sort by {name}"))
        });
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(cell, 2., HOVER);
        }
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Sort ascending, descending, then reset")
            .clicked()
        {
            sort = match sort {
                Some((c, false)) if c == col => Some((col, true)),
                Some((c, true)) if c == col => None,
                _ => Some((col, false)),
            };
        }
        layout.heading(
            ui,
            bounds,
            name,
            sort.filter(|&(c, _)| c == col).map(|(_, desc)| desc),
        );
    }
    if sort != view.sort {
        if !view.manual && browse.list.is_none() {
            app.library.track_sort = sort;
            app.mark_settings_dirty();
        }
        view.sort = sort;
        navigation::follow_selection(ui, browse);
    }
    view.rows(ui, app, browse)
}
