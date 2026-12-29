use super::*;

pub(super) enum Reset {
    Unity,
    Alternate,
    Held,
}

/// A shortcut owns the rail from press through release. Read the actual
/// press modifiers, since the current frame may also contain a key-up.
pub(super) fn action(ui: &Ui, response: &Response) -> Option<Reset> {
    // The returned slider ID can switch to its numeric editor during focus
    // loss. Each gain control has a stable, separate enclosing UI.
    let owner = ui.id().with("gain shortcut");
    let (pressed, down) = ui.input(|input| {
        let pressed = input.events.iter().rev().find_map(|event| match event {
            Event::PointerButton {
                pos,
                pressed: true,
                button: PointerButton::Primary,
                modifiers,
            } => Some((*pos, *modifiers)),
            _ => None,
        });
        (pressed, input.pointer.primary_down() && input.focused)
    });
    let held = ui
        .data_mut(|data| data.remove_temp::<bool>(owner))
        .is_some();
    let reset = if let Some((pos, mods)) = pressed {
        if !response.enabled()
            || !(response.is_pointer_button_down_on() || response.interact_pointer_pos().is_some())
            || !response.rect.contains(pos)
            || pos.x >= response.rect.left() + ui.spacing().slider_width
        {
            return None;
        }
        if mods.alt {
            Reset::Alternate
        } else if mods.ctrl || mods.command || mods.mac_cmd {
            Reset::Unity
        } else {
            return None;
        }
    } else if held {
        Reset::Held
    } else {
        return None;
    };
    if down {
        ui.data_mut(|data| data.insert_temp(owner, true));
    }
    Some(reset)
}
