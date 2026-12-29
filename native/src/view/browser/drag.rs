use super::*;
use crate::view::Channel;

// Library rows have stable IDs even if the displayed order changes during a drag.
struct TrackRow(usize);

pub(super) fn start(title: &Response, row: usize) {
    title.dnd_set_drag_payload(TrackRow(row));
    title.clone().on_hover_cursor(CursorIcon::Grab);
}

pub(super) fn track_target(ui: &Ui, target: &Response) -> Option<usize> {
    drop_target::<TrackRow>(ui, target).map(|row| row.0)
}

pub(super) fn drop_target<T: Send + Sync + 'static>(
    ui: &Ui,
    target: &Response,
) -> Option<std::sync::Arc<T>> {
    target.dnd_hover_payload::<T>()?;
    if !ui.input(|i| i.focused) {
        return None;
    }
    ui.painter()
        .rect_stroke(target.rect, 0., (2., ON), StrokeKind::Inside);
    if !ui.input(|i| i.pointer.primary_released()) {
        return None;
    }
    target.dnd_release_payload::<T>()
}

// File events on some platforms only carry paths. A stale pointer position
// from before the window lost focus must never select a crate or deck.
pub(super) fn drop_position(ui: &Ui) -> Option<Pos2> {
    ui.input(|i| {
        i.raw
            .events
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::PointerMoved(pos) => Some(Some(*pos)),
                Event::PointerGone => Some(None),
                _ => None,
            })
            .flatten()
    })
}

pub(in crate::view) fn deck(ui: &mut Ui, app: &mut Studio, d: usize, area: Rect, ch: &Channel) {
    if !DragAndDrop::has_payload_of_type::<TrackRow>(ui.ctx()) {
        return;
    }
    // A crate destination can cover part of a deck. Never load through it.
    let Some(point) = ui.input(|i| i.pointer.hover_pos().filter(|_| i.focused)) else {
        return;
    };
    if !area.contains(point) || ui.ctx().layer_id_at(point) != Some(ui.layer_id()) {
        return;
    }
    let idle = !ch.playing && app.pending[d].is_none() && !app.held[d];
    let color = if idle { CHANNEL[d] } else { GOLD };
    ui.painter()
        .rect_stroke(area, 0., (2., color), StrokeKind::Inside);
    let hint = if idle {
        format!("Load {}", NAMES[d])
    } else {
        format!("{} busy", NAMES[d])
    };
    let badge = Rect::from_center_size(area.center(), vec2(104., 28.));
    ui.painter().rect_filled(badge, 0., DARK);
    text(ui, badge.center(), Align2::CENTER_CENTER, &hint, 14., color);
    if ui.input(|i| i.pointer.primary_released())
        && let Some(row) = DragAndDrop::take_payload::<TrackRow>(ui.ctx())
    {
        if idle && row.0 < app.library.rows.len() {
            app.load_from_library(row.0, d);
        } else {
            app.message = format!(
                "Wait for deck {} to finish loading or pause it first.",
                NAMES[d]
            );
        }
    }
}

// Only keep this chooser visible for the drag that reached the arrow.
pub(super) fn crate_picker(ui: &Ui, menu: &Response, app: &Studio) -> Option<(usize, usize)> {
    let key = menu.id.with("drop onto another crate");
    let Some(payload) = DragAndDrop::payload::<TrackRow>(ui.ctx()) else {
        ui.data_mut(|d| d.remove::<usize>(key));
        return None;
    };
    if !ui.input(|i| i.focused) || !ui.is_enabled() || payload.0 >= app.library.rows.len() {
        return None;
    }
    let row = payload.0;
    let opening = ui.data(|d| d.get_temp::<usize>(key)) != Some(row);
    if opening {
        menu.dnd_hover_payload::<TrackRow>()?;
        ui.data_mut(|d| d.insert_temp(key, row));
    }
    Popup::from_response(menu)
        .id(key)
        .open(true)
        .width(260.)
        .gap(0.)
        .show(|ui| {
            if opening {
                crates::containing::reset_destinations(ui, row);
            }
            ui.strong("Add to crate");
            crates::containing::destinations(ui, app, row)
        })?
        .inner
        .map(|target| (target, row))
}
