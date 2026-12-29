use super::*;

const LENGTHS: [&str; 13] = [
    "1/32", "1/16", "1/8", "1/4", "1/2", "1", "2", "4", "8", "16", "32", "64", "128",
];
const PADS: usize = 8;

#[derive(Clone, Copy)]
enum Source {
    Pointer,
    Keyboard(Id, Key),
}

#[derive(Clone, Copy)]
struct Hold {
    deck: usize,
    epoch: u64,
    length: usize,
    source: Source,
}

pub(crate) struct Holds {
    active: Option<Hold>,
    first: [usize; 4],
}

impl Holds {
    pub(crate) fn beats(&self, d: usize, pad: usize) -> f64 {
        (1 << (self.first[d] + pad)) as f64 / 32.
    }
    pub(crate) fn retire_ui(&mut self, d: usize) {
        if self.active.is_some_and(|h| h.deck == d) {
            self.active = None;
        }
    }
}

impl Default for Holds {
    fn default() -> Self {
        Self {
            active: None,
            first: [2; 4],
        }
    }
}

pub(super) fn release_stale(ctx: &Context, app: &mut Studio) {
    let Some(hold) = app.rolls.active else { return };
    let d = hold.deck;
    // Deck replacement retires the old transport. Never release its successor.
    if app.deck_epoch[d] != hold.epoch {
        app.rolls.active = None;
        return;
    }
    let held = match hold.source {
        Source::Pointer => ctx.input(|i| i.pointer.primary_down() && !i.pointer.primary_released()),
        Source::Keyboard(id, key) => {
            ctx.memory(|m| m.has_focus(id))
                && ctx.input(|i| i.key_down(key) && !i.key_released(key))
        }
    };
    let keep = held
        && ctx.input(|i| i.focused)
        && app.pads == Some(d)
        && d < app.count
        && app.pending[d].is_none()
        && !app.held[d];
    let rolling = app.audio.edit(|e| {
        let deck = &mut e.decks[d];
        if !keep {
            deck.end_roll();
        }
        deck.rolling()
    });
    if !rolling {
        app.rolls.active = None;
    }
}

fn pressed(response: &Response) -> Option<Source> {
    if !response.enabled() || !response.ctx.input(|i| i.focused) {
        return None;
    }
    if response.is_pointer_button_down_on()
        && response
            .ctx
            .input(|i| i.pointer.primary_pressed() && i.pointer.primary_down())
    {
        response.request_focus();
        return Some(Source::Pointer);
    }
    if response.has_focus() {
        let key = response.ctx.input(|i| {
            i.events.iter().rev().find_map(|event| match event {
                Event::Key {
                    key: key @ (Key::Space | Key::Enter),
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if modifiers.is_none() && i.key_down(*key) => Some(*key),
                _ => None,
            })
        });
        if let Some(key) = key {
            return Some(Source::Keyboard(response.id, key));
        }
    }
    None
}

pub(super) fn pads(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let epoch = app.deck_epoch[d];
    let active = app.rolls.active.filter(|h| h.deck == d && h.epoch == epoch);
    let first = &mut app.rolls.first[d];
    ui.horizontal(|ui| {
        ui.label("Roll");
        ui.small("Hold a pad · Drag to resize");
        ui.add_enabled_ui(active.is_none(), |ui| {
            if ui
                .add_enabled(*first > 0, Button::new("÷2"))
                .on_hover_text("Halve pad lengths")
                .clicked()
            {
                *first -= 1;
            }
            if ui
                .add_enabled(*first + PADS < LENGTHS.len(), Button::new("×2"))
                .on_hover_text("Double pad lengths")
                .clicked()
            {
                *first += 1;
            }
        });
    });
    let first = *first;
    let enabled =
        app.pending[d].is_none() && !app.held[d] && !s.censoring && !s.slip_reverse && !s.slip_loop;
    let dragging = active.is_some_and(|h| matches!(h.source, Source::Pointer))
        && ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    let mut next = None;
    ui.push_id(("roll", d, epoch, first), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (length, &label) in LENGTHS.iter().enumerate().skip(first).take(PADS) {
                let selected = active.is_some_and(|h| h.length == length);
                let button = Button::new(label)
                    .min_size(vec2(35., 28.))
                    .fill(if selected { BLUE } else { CTRL });
                let response = ui.add_enabled(enabled, button).on_hover_text(
                    "Hold mouse, Space or Enter to repeat. Release to return to playback.",
                );
                let onset = pressed(&response);
                let resize = dragging
                    && !selected
                    && next.is_none()
                    && response.enabled()
                    && response.contains_pointer();
                if let Some(source) = onset.or(resize.then_some(Source::Pointer)) {
                    next = Some(Hold {
                        deck: d,
                        epoch,
                        source,
                        length,
                    });
                }
            }
        });
    });
    if let Some(hold) = next {
        let beats = (1 << hold.length) as f64 / 32.;
        match app.audio.edit(|e| e.decks[d].begin_roll(beats)) {
            Ok(()) => {
                app.midi.retire_roll(d);
                app.rolls.active = Some(hold);
                app.message.clear();
                ui.ctx().request_repaint();
            }
            Err(message) => app.message = message.into(),
        }
    }
}
