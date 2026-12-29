use super::{setlist::List, table::Rows, *};

pub(super) fn control(
    ui: &mut Ui,
    app: &mut Studio,
    columns: Rect,
    list: Option<List>,
    rows: &Rows,
    modal: bool,
) {
    let area = r(columns.right() - 194., columns.top(), 94., columns.height());
    let enabled = app.autoplay_enabled();
    if matches!(list, Some(List::History(_))) {
        // Appending a new entry would change the order we are walking.
        if enabled {
            app.set_autoplay(false);
        }
        let response = ui.interact(area, ui.id().with("autoplay"), Sense::hover());
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, false, "Autoplay unavailable in History")
        });
        response.on_hover_text(
            "History is a play log. Choose All tracks, a crate or Prepare to enable Autoplay.",
        );
        text(
            ui,
            area.center(),
            Align2::CENTER_CENTER,
            "Autoplay N/A",
            13.,
            SUB,
        );
        return;
    }
    let toggle = button(
        ui,
        area,
        "autoplay",
        if enabled {
            "Autoplay on"
        } else {
            "Autoplay off"
        },
        INK,
        if enabled { BLUE } else { CTRL },
    );
    if enabled && toggle.is_pointer_button_down_on() {
        // A slow click must claim every pending deck before the button is released.
        for deck in 0..app.count {
            app.cancel_autoplay(deck);
        }
        return;
    }
    if toggle
        .on_hover_text(
            "Play the next track in the visible order on each deck.\nRepeat takes priority. History turns Autoplay off.",
        )
        .clicked()
    {
        app.set_autoplay(!enabled);
        ui.ctx().request_repaint();
        return;
    }
    if !enabled {
        return;
    }
    let ended = app.autoplay_ended();
    if modal {
        return;
    }
    for (deck, row) in ended.into_iter().enumerate() {
        let Some(from) = row else { continue };
        let next = match rows {
            Rows::All(count) => (from + 1 < *count).then_some(from + 1),
            Rows::Ordered(ids) => ids
                .windows(2)
                .find(|pair| pair[0] == from)
                .map(|pair| pair[1]),
            Rows::Entries(entries) => {
                // In Prepare, playback normally removes the current track. A
                // retained track hidden by search must not restart the queue.
                if !app.library.retain_prepared && !app.library.prepared().contains(&from) {
                    entries
                        .iter()
                        .map(|&(row, _)| row)
                        .find(|row| !(0..app.count).any(|d| app.autoplay_pending(d) == Some(*row)))
                } else {
                    entries
                        .windows(2)
                        .find(|pair| pair[0].0 == from)
                        .map(|pair| pair[1].0)
                }
            }
        };
        if let Some(next) = next {
            app.advance_autoplay(deck, from, next, list == Some(List::Prepare));
        }
    }
}
