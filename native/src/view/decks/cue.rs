use super::*;

#[derive(Clone, Copy)]
struct Focus {
    deck: usize,
    epoch: u64,
    button: Id,
    play: Id,
}

impl Focus {
    fn current(self, app: &Studio) -> bool {
        self.deck < app.count
            && app.deck_epoch[self.deck] == self.epoch
            && app.pending[self.deck].is_none()
            && app.loaded[self.deck].is_some()
    }
}

pub(super) fn owns_focus(ctx: &Context, app: &Studio) -> bool {
    ctx.data(|d| d.get_temp::<Focus>(Id::new("cue focus")))
        .is_some_and(|f| f.current(app) && ctx.memory(|m| m.has_focus(f.button)))
}

fn hold_id() -> Id {
    Id::new("focused cue hold")
}

fn cancelled(ctx: &Context, app: &Studio) -> bool {
    app.pads.is_some()
        || app.editor.is_some()
        || app.restore_summary().is_some()
        || Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
        || ctx.input(|i| {
            !i.focused
                || i.key_pressed(Key::Escape)
                || i.events
                    .iter()
                    .any(|e| matches!(e, Event::Ime(_) | Event::WindowFocused(false)))
        })
}

pub(in crate::view) fn release_stale(ctx: &Context, app: &mut Studio) {
    let Some((owner, key)) = ctx.data(|d| d.get_temp::<(Focus, Key)>(hold_id())) else {
        return;
    };
    // A Play press can transfer pointer focus before its click latches the audition.
    if owner.current(app)
        && app.held[owner.deck]
        && !cancelled(ctx, app)
        && ctx.input(|i| i.key_down(key) && !i.key_released(key))
        && (ctx.memory(|m| m.has_focus(owner.button))
            || ctx.read_response(owner.play).is_some_and(|r| {
                r.is_pointer_button_down_on() || r.clicked_by(PointerButton::Primary)
            }))
    {
        return;
    }
    ctx.data_mut(|d| d.remove::<(Focus, Key)>(hold_id()));
    if app.deck_epoch[owner.deck] == owner.epoch {
        app.release_cue_button(owner.deck);
    }
}

pub(super) fn keyboard(app: &mut Studio, deck: usize, cue: &Response, play: &Response) {
    if !cue.enabled() || !cue.has_focus() {
        return;
    }
    let ctx = &cue.ctx;
    let owner = Focus {
        deck,
        epoch: app.deck_epoch[deck],
        button: cue.id,
        play: play.id,
    };
    ctx.data_mut(|d| d.insert_temp(Id::new("cue focus"), owner));
    if app.held[deck] || cancelled(ctx, app) || !owner.current(app) {
        return;
    }
    let press = ctx.input(|i| {
        if i.pointer.any_down()
            || i.pointer.any_released()
            || !i.modifiers.is_none()
            || i.key_pressed(Key::Tab)
        {
            return None;
        }
        i.events.iter().find_map(|e| match e {
            Event::Key {
                key: key @ (Key::Space | Key::Enter),
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if modifiers.is_none() => Some(*key),
            _ => None,
        })
    });
    if let Some(key) = press {
        app.press_cue_button(deck);
        if app.held[deck] {
            ctx.data_mut(|d| d.insert_temp(hold_id(), (owner, key)));
        }
        ctx.request_repaint();
    }
}
