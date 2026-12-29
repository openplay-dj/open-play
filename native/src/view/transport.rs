use super::*;
use crate::engine::Deck;

#[cfg(test)]
mod tests;

// A single frame can contain both blur and refocus while the pointer stays down.
pub(super) fn interrupted(input: &InputState) -> bool {
    !input.focused
        || input.key_pressed(Key::Escape)
        || input
            .events
            .iter()
            .any(|e| matches!(e, Event::WindowFocused(false) | Event::Ime(_)))
}

pub(super) fn pointer_cue(ctx: &Context, app: &mut Studio) {
    if !app.held.contains(&true) {
        return;
    }
    if ctx.input(|i| interrupted(i) || i.pointer.primary_released() || !i.pointer.primary_down()) {
        app.finish_pointer_cue(false);
    } else if latch_requested(ctx) {
        app.finish_pointer_cue(true);
    }
}

pub(super) fn blocked(ctx: &Context, app: &Studio) -> bool {
    app.pads.is_some()
        || app.editor.is_some()
        || app.picker.pending()
        || app.restore_summary().is_some()
        || (ctx.wants_keyboard_input() && !decks::shortcut_focus(ctx, app))
        || Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
}

pub(super) fn playback_modifiers(mods: Modifiers, require_shift: bool) -> bool {
    mods == if require_shift {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    }
}

fn delete_chord(mods: Modifiers) -> bool {
    mods.shift
        && !mods.alt
        && (mods.ctrl || mods.command || mods.mac_cmd)
        && !(mods.mac_cmd && mods.ctrl)
}

fn undo_load(input: &InputState) -> bool {
    !input.modifiers.alt
        && !input.modifiers.shift
        && !input.pointer.any_down()
        && !input.pointer.any_pressed()
        && !input.pointer.any_released() && input.events.iter().any(|e| {
        matches!(e,
            Event::Key { key: Key::Z, pressed: true, repeat: false, modifiers, .. }
            if !(modifiers.mac_cmd && modifiers.ctrl)
                && (modifiers.matches_exact(Modifiers::COMMAND) || *modifiers == Modifiers::CTRL)
        )
    })
}

fn digit(key: Key) -> Option<(usize, usize)> {
    use Key::*;
    [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0]
        .iter()
        .position(|&k| k == key)
        .map(|i| (i / 5, i % 5))
}

fn release_digit(app: &mut Studio, d: usize) {
    if app.pitch_play.digit[d].take().is_some() {
        app.release_pitch(d);
    }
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
    let cancel = was_blocked || blocked(ctx, app) || ctx.input(interrupted);
    // Check focus both before and after editors consume input. A text undo
    // must never replace a track even if the editor closes in the same frame.
    if !cancel && ctx.input(undo_load) {
        if let Some(deck) = app.active_deck.filter(|&d| d < app.count) {
            app.previous(deck);
        } else {
            app.message = "Select a deck to undo a load.".into();
        }
    }
    ctx.input(|input| {
        if !cancel {
            for event in &input.events {
                let Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    modifiers,
                } = event
                else {
                    continue;
                };
                // On a shifted number row, the logical key may be punctuation.
                let number = physical_key.and_then(digit).or_else(|| digit(*key));
                let d = if let Some((deck, _)) = number {
                    deck
                } else {
                    match key {
                        Key::W | Key::I | Key::Q | Key::U | Key::O | Key::P => 0,
                        Key::S | Key::K | Key::A | Key::J => 1,
                        _ => continue,
                    }
                };
                if !pressed {
                    if let Some((_, pad)) = number {
                        if app.pitch_play.digit[d] == Some(pad) {
                            release_digit(app, d);
                        }
                    } else if *key == CUE[d] {
                        app.release_cue_key(d);
                    } else if *key == CENSOR[d] {
                        end_censor(app, d, &mut owners[d]);
                    }
                    continue;
                }
                // Stop and Pause all have priority over a simultaneous keyboard start.
                if input.pointer.primary_pressed()
                    || input.pointer.primary_released()
                    || *repeat
                    || app.pending[d].is_some()
                    || app.loaded[d].is_none()
                {
                    continue;
                }
                let allowed = |mods| playback_modifiers(mods, app.library.playback_shift);
                let play = allowed(*modifiers) && allowed(input.modifiers);
                if let Some((_, pad)) = number {
                    let clear = delete_chord(*modifiers) && delete_chord(input.modifiers);
                    if play || clear {
                        let slot = app.cue_slots(d)[pad];
                        if app.hot_pad(d, slot, clear) {
                            app.pitch_play.digit[d] = Some(pad);
                        }
                    }
                    continue;
                }
                if !play {
                    continue;
                }
                match key {
                    Key::W | Key::S => app.act(d, Deck::toggle),
                    Key::I | Key::K if !app.held[d] => app.press_cue_key(d),
                    Key::Q | Key::A => app.reverse(d),
                    Key::O => app.loop_marker(0, true),
                    Key::P => app.loop_marker(0, false),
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
            if cancel {
                release_digit(app, d);
            }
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
