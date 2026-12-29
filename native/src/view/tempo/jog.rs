use super::*;

const KEYS: [Key; 4] = [Key::T, Key::Y, Key::G, Key::H];
const STEP: f64 = 0.04;

#[derive(Clone, Copy, Default)]
struct Holds {
    keys: [Option<u64>; 4],
    pointer: Option<(usize, u64, f64)>,
}

impl Holds {
    fn active(&self, d: usize) -> bool {
        self.pointer.is_some_and(|(deck, ..)| deck == d)
            || (d < 2 && (self.keys[d * 2].is_some() || self.keys[d * 2 + 1].is_some()))
    }

    fn bend(&self, d: usize) -> f64 {
        let pointer = self
            .pointer
            .filter(|(deck, ..)| *deck == d)
            .map_or(0., |(_, _, sign)| sign);
        let keys = if d < 2 {
            self.keys[2 * d + 1].is_some() as i8 - self.keys[2 * d].is_some() as i8
        } else {
            0
        };
        (pointer + keys as f64) * STEP
    }

    fn clear(&mut self, d: usize) {
        if d < 2 {
            self.keys[d * 2..d * 2 + 2].fill(None);
        }
        if self.pointer.is_some_and(|(deck, ..)| deck == d) {
            self.pointer = None;
        }
    }
}

pub(super) fn pointer(response: Response, app: &Studio, d: usize, i: usize, sign: f64) {
    let description = || {
        let shortcut = KEYS.get(2 * d + i).map_or_else(String::new, |key| {
            let prefix = if app.library.playback_shift {
                "Shift+"
            } else {
                ""
            };
            format!(" ({prefix}{key:?})")
        });
        let action = if sign < 0. { "slow down" } else { "speed up" };
        format!(
            "Deck {} · hold to {action}{shortcut} · release to return",
            NAMES[d]
        )
    };
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), description()));
    if response.enabled()
        && response.is_pointer_button_down_on()
        && response.ctx.input(|input| input.pointer.primary_pressed())
    {
        response
            .ctx
            .data_mut(|data| data.insert_temp(Id::new("jog start"), (d, app.deck_epoch[d], sign)));
    }
    response.on_hover_ui(|ui| {
        ui.label(description());
    });
}

// Collect presses after all editors and modals have had a chance to take focus.
// Key state alone cannot establish ownership after a stop, replacement or blur.
pub(in crate::view) fn finish_jog(ctx: &Context, app: &Studio) {
    let id = Id::new("jog holds");
    let (prior, pointer) = ctx.data_mut(|data| {
        (
            data.get_temp::<Holds>(id).unwrap_or_default(),
            data.remove_temp::<(usize, u64, f64)>(Id::new("jog start")),
        )
    });
    let mut next = prior;
    let blocked = app.editor.is_some()
        || app.pads.is_some()
        || app.restore_summary().is_some()
        || Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some());
    let typing = ctx.wants_keyboard_input() && !crate::view::decks::shortcut_focus(ctx, app);
    ctx.input(|i| {
        if blocked
            || !i.focused
            || i.events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)))
        {
            next = Holds::default();
            return;
        }
        if i.pointer.primary_pressed() || i.pointer.primary_released() {
            next.pointer = pointer;
        }
        if !i.pointer.primary_down() {
            next.pointer = None;
        }
        if typing || i.events.iter().any(|e| matches!(e, Event::Ime(_))) {
            next.keys.fill(None);
            return;
        }
        for (index, key) in KEYS.into_iter().enumerate() {
            if !i.key_down(key) || i.key_released(key) {
                next.keys[index] = None;
            }
        }
        let allowed =
            |mods| super::super::transport::playback_modifiers(mods, app.library.playback_shift);
        for e in &i.events {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = e
                && allowed(*modifiers)
                && allowed(i.modifiers)
                && i.key_down(*key)
                && let Some(index) = KEYS.iter().position(|k| k == key)
            {
                next.keys[index] = Some(app.deck_epoch[index / 2]);
            }
        }
    });
    if !(0..4).any(|d| prior.active(d) || next.active(d)) {
        return;
    }
    app.audio.edit(|engine| {
        for (d, deck) in engine.decks.iter_mut().enumerate() {
            if !prior.active(d) && !next.active(d) {
                continue;
            }
            if d >= app.count
                || !deck.playing
                || app.pending[d].is_some()
                || deck.scratching()
                || deck.auditioning()
            {
                next.clear(d);
            } else {
                if d < 2 {
                    for key in &mut next.keys[2 * d..2 * d + 2] {
                        if *key != Some(app.deck_epoch[d]) {
                            *key = None;
                        }
                    }
                }
                if next
                    .pointer
                    .is_some_and(|(deck, epoch, _)| deck == d && epoch != app.deck_epoch[d])
                {
                    next.pointer = None;
                }
            }
            deck.set_hand_bend(next.bend(d));
        }
    });
    ctx.data_mut(|data| data.insert_temp(id, next));
}

#[cfg(test)]
mod tests;
