use super::*;

pub(super) fn pointer_state(response: &Response, lane: Lane, span: f64) -> Option<Source> {
    let focused = response.has_focus();
    let pointer = response.is_pointer_button_down_on();
    let rect = response.rect;
    response.ctx.input(|i| {
        if i.events.iter().any(|e| matches!(e, Event::Ime(_))) {
            return None;
        }
        i.events.iter().find_map(|e| match *e {
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                modifiers,
                pos,
            } if pointer
                && rect.contains(pos)
                && i.pointer.primary_down()
                && !modifiers.command
                && !modifiers.ctrl
                && !modifiers.alt
                && !modifiers.mac_cmd =>
            {
                Some(Source::Pointer {
                    anchor: 0.,
                    origin: pos,
                    vertical: lane.vertical,
                    scale: span / f64::from(lane.along()) * if modifiers.shift { 0.1 } else { 1. },
                })
            }
            Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                ..
            } if focused
                && modifiers.is_none()
                && i.key_down(key)
                && (matches!(
                    key,
                    Key::ArrowLeft | Key::ArrowRight | Key::Space | Key::Enter
                ) || lane.vertical && matches!(key, Key::ArrowUp | Key::ArrowDown)) =>
            {
                Some(Source::Key {
                    vertical: lane.vertical,
                    id: response.id,
                    key,
                })
            }
            _ => None,
        })
    })
}

pub(super) fn pointer(ctx: &Context) -> Option<(Pos2, bool)> {
    ctx.input(|i| {
        // A pointer-up can be the only event carrying the final displacement.
        let release = i.events.iter().find_map(|e| match e {
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                pos,
                ..
            } => Some(*pos),
            _ => None,
        });
        let pos = release.or_else(|| i.pointer.interact_pos())?;
        if !pos.is_finite()
            || (release.is_none() && (!i.pointer.primary_down() || i.pointer.hover_pos().is_none()))
        {
            return None;
        }
        Some((pos, release.is_some()))
    })
}
