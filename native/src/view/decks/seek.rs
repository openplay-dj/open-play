use super::*;

fn id(app: &Studio, d: usize) -> Id {
    Id::new(("deck overview", d, app.deck_epoch[d]))
}

// Clicking an overview must not disable transport shortcuts. A previous
// track's focus cannot grant keyboard access to its replacement.
pub(in crate::view) fn owns_focus(ctx: &Context, app: &Studio) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|focused| {
        (0..app.count)
            .any(|d| app.pending[d].is_none() && app.loaded[d].is_some() && focused == id(app, d))
    })
}

enum Target {
    Fraction(f64),
    Seconds(f64),
}

fn keyboard(ui: &Ui, seek: &Response) -> Option<(Target, bool)> {
    if !seek.has_focus() {
        return None;
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            seek.id,
            EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            },
        );
    });
    ui.painter()
        .rect_stroke(seek.rect, 0., (1.5, ON), StrokeKind::Inside);
    ui.input(|input| {
        if input.pointer.any_down()
            || input.pointer.any_released()
            || input.key_pressed(Key::Tab)
            || input.events.iter().any(|e| matches!(e, Event::Ime(_)))
        {
            return None;
        }
        input.events.iter().find_map(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            if *modifiers != input.modifiers
                || !(modifiers.is_none() || *modifiers == Modifiers::SHIFT)
            {
                return None;
            }
            let target = match key {
                Key::ArrowLeft => Target::Seconds(-1.),
                Key::ArrowRight => Target::Seconds(1.),
                Key::Home => Target::Fraction(0.),
                Key::End => Target::Fraction(1.),
                _ => return None,
            };
            Some((target, modifiers.shift))
        })
    })
}

fn pointer(ui: &Ui, seek: &Response) -> Option<(Target, bool)> {
    let pos = seek.interact_pointer_pos()?;
    let owned = seek.is_pointer_button_down_on() || seek.clicked_by(PointerButton::Primary);
    let dragging = seek.dragged_by(PointerButton::Primary);
    let (started, moved, shift) = ui.input(|i| {
        (
            i.pointer.primary_pressed() && owned,
            dragging && i.pointer.delta().x != 0.,
            i.modifiers.shift,
        )
    });
    if started {
        seek.request_focus();
    }
    if !started && !moved {
        return None;
    }
    let fraction = ((pos.x - seek.rect.left()) / seek.rect.width()) as f64;
    Some((Target::Fraction(fraction), shift))
}

pub(super) fn preview(ui: &mut Ui, app: &mut Studio, d: usize, area: Rect, state: &Channel) {
    let Some(track) = &state.track else { return };
    let seek = ui.interact(area, id(app, d), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Click or drag to seek. ←/→ moves one second. Home/End jumps to either end. Hold Shift to override seek protection.");
    seek.widget_info(|| {
        WidgetInfo::slider(
            ui.is_enabled() && !app.held[d],
            state.position / f64::from(track.rate),
            format!("Deck {} position in seconds", NAMES[d]),
        )
    });
    if ui.input(|i| {
        !i.focused
            || i.events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)))
    }) {
        seek.surrender_focus();
        return;
    }
    if !ui.is_enabled()
        || app.held[d]
        || app.pads.is_some()
        || app.editor.is_some()
        || app.restore_summary().is_some()
        || Popup::is_any_open(ui.ctx())
        || ui.memory(|m| m.top_modal_layer().is_some())
    {
        return;
    }
    let Some((target, shift)) = pointer(ui, &seek).or_else(|| keyboard(ui, &seek)) else {
        return;
    };
    let result = app.audio.edit(|engine| {
        let deck = &engine.decks[d];
        if deck.playing && app.library.protect_seek && !shift {
            return Err("Seek protected. Hold Shift to move the playhead.");
        }
        // Measure a relative move at the instant of the edit, not against
        // the cursor rendered before the last audio callback.
        let fraction = match target {
            Target::Fraction(position) => position,
            Target::Seconds(delta) => {
                (deck.position + delta * f64::from(track.rate)) / track.samples.len() as f64
            }
        };
        engine.seek_preview(d, fraction)
    });
    if result.is_ok() {
        app.cancel_autoplay(d);
        ui.ctx().request_repaint();
    }
    app.message = result.err().unwrap_or_default().into();
}
