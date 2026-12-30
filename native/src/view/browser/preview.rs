use super::*;

pub(super) fn cell(ui: &mut Ui, app: &Studio, row: usize, rect: Rect, name: &str) -> bool {
    let bins = &app.library.rows[row].overview;
    let failed = app.failed.contains(&row);
    let mut area = rect;
    if !bins.is_empty() {
        if !failed {
            wave::preview(ui.painter(), rect, bins);
            return false;
        }
        // Keep the last known waveform visible while the drive is offline.
        area = rect.with_min_x(rect.right() - 70.);
        wave::preview(ui.painter(), rect.with_max_x(area.left() - 6.), bins);
    }
    if app.preview_pending(row) {
        let caption = if app.preview_queued(row) {
            "Queued"
        } else if failed {
            "Retrying…"
        } else {
            "Preparing…"
        };
        text(ui, area.center(), Align2::CENTER_CENTER, caption, 12., SUB);
        return false;
    }
    let (caption, color) = if failed {
        ("Retry", GOLD)
    } else {
        ("Build preview", ON)
    };
    let btn = button(ui, area, ("preview", row), caption, color, CTRL);
    btn.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            true,
            format!("{caption} waveform preview for {name}"),
        )
    });
    btn.on_hover_text(if failed {
        "Reconnect the drive and retry the original file. If it moved, choose Relink."
    } else {
        "Prepare this waveform without loading a deck or resuming the rest of the queue."
    })
    .clicked()
}

// egui counts successive clicks across widgets. Never let a click in another
// row or a Retry that just disappeared count as the first half of a load.
pub(super) fn double_click(title: &Response, app: &Studio, row: usize) -> Option<Action> {
    let id = Id::new("library load click");
    if title.clicked() && !title.ctx.input(|i| i.modifiers.is_none()) {
        title
            .ctx
            .data_mut(|d| d.remove::<((Id, usize, u64), Pos2, f64)>(id));
        return None;
    }
    if !title.clicked_by(PointerButton::Primary) {
        return None;
    }
    let deck = app.active_deck.filter(|&d| d < app.count)?;
    let pos = title.interact_pointer_pos()?;
    let key = (title.id, deck, app.deck_epoch[deck]);
    let now = title.ctx.input(|i| i.time);
    let first = title.ctx.data_mut(|d| {
        let prior = d.get_temp::<((Id, usize, u64), Pos2, f64)>(id);
        d.insert_temp(id, (key, pos, now));
        prior
    });
    let options = title.ctx.options(|o| o.input_options);
    if title.double_clicked()
        && first.is_some_and(|(k, p, time)| {
            k == key
                && p.distance(pos) <= options.max_click_dist
                && now - time <= options.max_double_click_delay
        })
        && app.pending[deck].is_none()
    {
        Some(Action::Load(row, deck))
    } else {
        None
    }
}
