use super::*;
use crate::engine::Deck;

pub(super) fn pointer_cue(ctx: &Context, app: &mut Studio) {
    if !app.held.contains(&true) {
        return;
    }
    if ctx.input(|i| !i.focused || i.pointer.primary_released() || !i.pointer.primary_down()) {
        app.finish_pointer_cue(false);
    } else if latch_requested(ctx) {
        app.finish_pointer_cue(true);
    }
}

pub(super) fn blocked(ctx: &Context, app: &Studio) -> bool {
    app.pads.is_some()
        || app.editor.is_some()
        || app.restore_summary().is_some()
        || ctx.wants_keyboard_input()
        || Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
}

const CUE: [Key; 2] = [Key::I, Key::K];
const CENSOR: [Key; 2] = [Key::U, Key::J];

fn end_censor(app: &Studio, d: usize, owner: &mut Option<u64>) {
    if owner.take() == Some(app.deck_epoch[d]) {
        app.audio.edit(|e| e.decks[d].end_censor());
    }
}

// Read after editors and popups have handled focus. Releases are independent
// of the modifiers and focus that were present at the original press.
pub(super) fn keys(ctx: &Context, app: &mut Studio, was_blocked: bool) {
    let id = Id::new("keyboard censor owners");
    let mut owners = ctx
        .data(|d| d.get_temp::<[Option<u64>; 2]>(id))
        .unwrap_or_default();
    let cancel = was_blocked
        || blocked(ctx, app)
        || ctx.input(|i| {
            !i.focused
                || i.key_pressed(Key::Escape)
                || i.events
                    .iter()
                    .any(|e| matches!(e, Event::WindowFocused(false) | Event::Ime(_)))
        });
    ctx.input(|input| {
        if !cancel {
            for event in &input.events {
                let Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                let d = match key {
                    Key::W | Key::I | Key::Q | Key::U | Key::O | Key::P => 0,
                    Key::S | Key::K | Key::A | Key::J => 1,
                    _ => continue,
                };
                if !pressed {
                    if *key == CUE[d] {
                        app.release_cue_key(d);
                    }
                    if *key == CENSOR[d] {
                        end_censor(app, d, &mut owners[d]);
                    }
                    continue;
                }
                // Stop and Pause all have priority over a simultaneous keyboard start.
                if input.pointer.primary_pressed()
                    || input.pointer.primary_released()
                    || *repeat
                    || !modifiers.is_none()
                    || !input.modifiers.is_none()
                    || app.pending[d].is_some()
                    || app.loaded[d].is_none()
                {
                    continue;
                }
                match key {
                    Key::W | Key::S => app.act(d, Deck::toggle),
                    Key::I | Key::K if !app.held[d] => {
                        app.act(d, Deck::cue_down);
                        app.cue_keys[d] = app.held[d];
                    }
                    Key::Q | Key::A => app.reverse(d),
                    Key::O => app.edit_loop(0, Deck::loop_in),
                    Key::P => app.edit_loop(0, Deck::loop_out),
                    Key::U | Key::J if !app.held[d] => {
                        match app.audio.edit(|e| e.decks[d].begin_censor()) {
                            Ok(()) => owners[d] = Some(app.deck_epoch[d]),
                            Err(message) => app.message = message.into(),
                        }
                    }
                    _ => {}
                }
            }
        }
        for d in 0..2 {
            if cancel || !input.key_down(CUE[d]) {
                app.release_cue_key(d);
            }
            if cancel || !input.key_down(CENSOR[d]) {
                end_censor(app, d, &mut owners[d]);
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(id, owners));
}
