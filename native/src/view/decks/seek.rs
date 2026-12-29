use super::*;

pub(super) fn preview(ui: &mut Ui, app: &mut Studio, d: usize, area: Rect, playing: bool) {
    let protected = playing && app.library.protect_seek;
    let seek = ui
        .interact(area, ui.id().with("seek"), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if protected {
            "Hold Shift to seek while playing"
        } else {
            "Click or drag to seek"
        });
    if !ui.is_enabled() || app.held[d] {
        return;
    }
    let Some(pos) = seek.interact_pointer_pos() else {
        return;
    };
    let owned = seek.is_pointer_button_down_on() || seek.clicked_by(PointerButton::Primary);
    let dragging = seek.dragged_by(PointerButton::Primary);
    let (move_head, override_lock) = ui.input(|i| {
        let pointer = &i.pointer;
        let started = pointer.primary_pressed() && owned;
        let moved = dragging && pointer.delta().x != 0.;
        (i.focused && (started || moved), i.modifiers.shift)
    });
    if !move_head {
        return;
    }
    if protected && !override_lock {
        app.message = "Seek protected. Hold Shift to move the playhead.".into();
        return;
    }
    app.cancel_autoplay(d);
    let fraction = ((pos.x - area.left()) / area.width()) as f64;
    let result = app.audio.edit(|e| e.seek_preview(d, fraction));
    app.message = result.err().unwrap_or_default().into();
}
