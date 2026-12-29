use super::*;
mod slicer;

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
    pad: usize,
    slicing: bool,
    source: Source,
    started: u64,
}

pub(crate) struct Holds {
    active: Option<Hold>,
    first: [usize; 4],
    slicer: [slicer::Settings; 4],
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
            slicer: Default::default(),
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
    // Cleanup runs before input and again after the panel. A release followed
    // by a new press in one frame belongs only to the earlier owner.
    let fresh = hold.started == ctx.cumulative_frame_nr();
    let held = match hold.source {
        Source::Pointer => {
            ctx.input(|i| i.pointer.primary_down() && (fresh || !i.pointer.primary_released()))
        }
        Source::Keyboard(id, key) => {
            ctx.memory(|m| m.has_focus(id))
                && ctx.input(|i| i.key_down(key) && (fresh || !i.key_released(key)))
        }
    };
    let keep = held
        && ctx.input(accepts_pad_input)
        && !app.show_banks
        && app.rolls.slicer[d].enabled == hold.slicing
        && app.pads == Some(d)
        && d < app.count
        && app.pending[d].is_none()
        && !app.held[d];
    let rolling = app.audio.edit(|e| {
        let deck = &mut e.decks[d];
        if deck.slip_loop() || deck.slicing() != hold.slicing {
            return false;
        }
        if !keep {
            deck.end_roll();
        }
        deck.rolling()
    });
    if !rolling {
        app.rolls.active = None;
    }
}

fn accepts_pad_input(input: &InputState) -> bool {
    input.focused
        && !input.key_pressed(Key::Escape)
        && !input
            .events
            .iter()
            .any(|e| matches!(e, Event::WindowFocused(false) | Event::Ime(_)))
}

fn pressed(response: &Response) -> Option<Source> {
    if !response.enabled() || !response.ctx.input(accepts_pad_input) {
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
        let key = response.ctx.input(|input| {
            let mut onset = None;
            for event in &input.events {
                let Event::Key {
                    key: key @ (Key::Space | Key::Enter),
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                if modifiers.is_none() || modifiers.shift_only() {
                    onset = Some(*key);
                } else if onset == Some(*key) {
                    // A second, modified down must not inherit a tap from this frame.
                    onset = None;
                }
            }
            onset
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
    let enabled = d < app.count
        && app.pending[d].is_none()
        && !app.held[d]
        && !s.censoring
        && !s.slip_reverse
        && !s.slip_loop;
    let slicing = &mut app.rolls.slicer[d].enabled;
    let first = &mut app.rolls.first[d];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.selectable_value(slicing, false, "Roll");
        ui.selectable_value(slicing, true, "Slicer");
        if *slicing {
            ui.small("Hold or drag · Release to return");
        } else {
            ui.small("Hold · Drag to resize");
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
        }
    });
    let slicing = *slicing;
    let first = *first;
    let (labels, columns, width) = if slicing {
        slicer::controls(ui, app, d, enabled && active.is_none() && !s.rolling);
        (&slicer::LABELS[..], 4, 82.)
    } else {
        (&LENGTHS[first..first + PADS], PADS, 35.)
    };
    let dragging = active
        .is_some_and(|h| h.slicing == slicing && matches!(h.source, Source::Pointer))
        && ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    let mut next = None;
    ui.push_id(("roll", d, epoch, first, slicing), |ui| {
        for (row, group) in labels.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for (col, &label) in group.iter().enumerate() {
                    let pad = row * columns + col;
                    let selected = active.is_some_and(|h| h.slicing == slicing && h.pad == pad);
                    let button = Button::new(label)
                        .min_size(vec2(width, 28.))
                        .selected(selected)
                        .fill(if selected { BLUE } else { CTRL });
                    let response = ui.add_enabled(enabled, button).on_hover_text(
                        "Hold mouse, Space or Enter to repeat. Release to return to playback.",
                    );
                    response.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::Button,
                            response.enabled(),
                            selected,
                            format!("Deck {} {label}", NAMES[d]),
                        )
                    });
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
                            started: ui.ctx().cumulative_frame_nr(),
                            pad,
                            slicing,
                        });
                    }
                }
            });
        }
    });
    if let Some(hold) = next {
        let settings = app.rolls.slicer[d];
        let beats = app.rolls.beats(d, hold.pad);
        let result = app.audio.edit(|e| {
            if slicing {
                e.decks[d].begin_slice(settings.domain, settings.divisor, hold.pad)
            } else {
                e.decks[d].begin_roll(beats)
            }
        });
        match result {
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
