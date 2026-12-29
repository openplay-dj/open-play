use super::*;

pub(crate) struct Hold {
    deck: usize,
    epoch: u64,
    id: Id,
    pointer: bool,
    space: bool,
    enter: bool,
}

pub(super) fn release_stale(ctx: &Context, app: &mut Studio) {
    let Some(hold) = &mut app.censor_hold else {
        return;
    };
    let d = hold.deck;
    if hold.epoch != app.deck_epoch[d] {
        app.censor_hold = None;
        return;
    }
    let focused = ctx.memory(|m| m.has_focus(hold.id));
    let active = ctx.input(|i| {
        // The pointer owns the hold through movement outside the button.
        hold.pointer &= i.pointer.primary_down() && !i.pointer.primary_released();
        hold.space &= focused && i.key_down(Key::Space) && !i.key_released(Key::Space);
        hold.enter &= focused && i.key_down(Key::Enter) && !i.key_released(Key::Enter);
        i.focused && !i.key_pressed(Key::Escape) && (hold.pointer || hold.space || hold.enter)
    });
    let keep =
        active && app.pads == Some(d) && d < app.count && app.pending[d].is_none() && !app.held[d];
    if !keep {
        app.audio.edit(|e| e.decks[d].end_censor());
        app.censor_hold = None;
        ctx.request_repaint();
    }
}

fn gesture(response: &Response, app: &mut Studio, d: usize, s: &Channel) {
    let epoch = app.deck_epoch[d];
    if let Some(hold) = &mut app.censor_hold {
        if hold.deck != d || hold.epoch != epoch || hold.id != response.id {
            return;
        }
        if !s.censoring || !response.enabled() {
            app.censor_hold = None;
            if s.censoring {
                app.audio.edit(|e| e.decks[d].end_censor());
            }
            return;
        }
    }
    if !response.enabled() || !response.ctx.input(|i| i.focused) {
        return;
    }
    let pointer = response.is_pointer_button_down_on()
        && response
            .ctx
            .input(|i| i.pointer.primary_pressed() && i.pointer.primary_down());
    if pointer {
        response.request_focus();
    }
    let pressed = |key: Key| {
        response.has_focus()
            && response.ctx.input(|i| {
                i.key_down(key)
                    && i.events.iter().any(|event| {
                        matches!(
                            event,
                            Event::Key { key: k, pressed: true, repeat: false, modifiers, .. }
                                if *k == key && modifiers.is_none()
                        )
                    })
            })
    };
    let space = pressed(Key::Space);
    let enter = pressed(Key::Enter);
    if !(pointer || space || enter) {
        return;
    }
    if let Some(hold) = &mut app.censor_hold {
        hold.pointer |= pointer;
        hold.space |= space;
        hold.enter |= enter;
    } else {
        match app.audio.edit(|e| e.decks[d].begin_censor()) {
            Ok(()) => {
                app.censor_hold = Some(Hold {
                    deck: d,
                    epoch,
                    id: response.id,
                    pointer,
                    space,
                    enter,
                });
                app.message.clear();
                response.ctx.request_repaint();
            }
            Err(message) => app.message = message.into(),
        }
    }
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let ready = s.track.is_some() && app.pending[d].is_none() && !app.held[d];
    ui.push_id(("direction", d, app.deck_epoch[d]), |ui| {
        ui.horizontal(|ui| {
            let mut slip = s.slip;
            if ui.add_enabled(ready, Checkbox::new(&mut slip, "Slip"))
                .on_hover_text("While playing, held pads, Reverse and auto loops keep the track moving underneath. End the effect or disable Slip to return.")
                .changed()
            {
                app.audio.edit(|e| e.decks[d].set_slip(slip));
            }
            let mut reverse = s.reverse || s.slip_reverse;
            if ui.add_enabled(ready && !s.censoring && !s.rolling, Checkbox::new(&mut reverse, "Reverse"))
                .on_hover_text("Toggle backward playback on this deck.")
                .on_disabled_hover_text("Load a track and release Cue, Censor or Roll first.")
                .changed()
            {
                app.reverse(d);
            }
            let button = Button::new("Censor").min_size(vec2(66., 26.))
                .fill(if s.censoring { BLUE } else { CTRL });
            let response = ui.add_enabled(ready && s.playing && !reverse && !s.rolling, button)
                .on_hover_text("Hold the mouse, Space or Enter to reverse. Release to rejoin playback.")
                .on_disabled_hover_text("Play forward and release Cue, Reverse or Roll first.");
            gesture(&response, app, d, s);
            let mut repeat = s.repeat;
            if ui.add_enabled(ready, Checkbox::new(&mut repeat, "Repeat"))
                .on_hover_text("Restart at the end. Sync may skip part of the first beat to stay in time.")
                .changed()
            {
                app.cancel_autoplay(d);
                app.audio.edit(|e| e.decks[d].repeat = repeat);
            }
        });
    });
}
