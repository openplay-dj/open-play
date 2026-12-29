use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
enum Range {
    Down,
    #[default]
    Middle,
    Up,
}

impl Range {
    fn shifts(self) -> [i8; 8] {
        match self {
            Self::Down => [-3, -2, -1, 0, -7, -6, -5, -4],
            Self::Middle => [0, 1, 2, 3, -4, -3, -2, -1],
            Self::Up => [4, 5, 6, 7, 0, 1, 2, 3],
        }
    }
}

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
    source: Source,
    latched: bool,
    pitched: bool,
}

#[derive(Default)]
pub(crate) struct State {
    enabled: [bool; 4],
    range: [Range; 4],
    hold: Option<Hold>,
    pub(super) digit: [Option<usize>; 4],
}

impl State {
    pub(crate) fn reset(&mut self, d: usize) {
        self.enabled[d] = false;
        self.range[d] = Range::default();
        self.retire_ui(d);
    }
    pub(crate) fn shift(&self, d: usize, pad: usize) -> i8 {
        self.range[d].shifts()[pad]
    }
    pub(crate) fn retire_ui(&mut self, d: usize) {
        self.digit[d] = None;
        if self.hold.is_some_and(|h| h.deck == d) {
            self.hold = None;
        }
    }
}

pub(super) fn release_stale(ctx: &Context, app: &mut Studio) {
    let Some(hold) = app.pitch_play.hold else {
        return;
    };
    let d = hold.deck;
    if app.deck_epoch[d] != hold.epoch {
        app.pitch_play.hold = None;
        return;
    }
    let down = match hold.source {
        Source::Pointer => ctx.input(|i| i.pointer.primary_down() && !i.pointer.primary_released()),
        Source::Keyboard(id, key) => {
            ctx.memory(|m| m.has_focus(id))
                && ctx.input(|i| i.key_down(key) && !i.key_released(key))
        }
    };
    if !down
        || ctx.input(|i| !i.focused || i.key_pressed(Key::Escape))
        || app.pads != Some(d)
        || app.pitch_play.enabled[d] != hold.pitched
        || d >= app.count
        || app.pending[d].is_some()
        || app.held[d]
    {
        app.pitch_play.hold = None;
        app.release_pitch(d);
        ctx.request_repaint();
    } else if matches!(hold.source, Source::Pointer) && !hold.latched && latch_requested(ctx) {
        app.pitch_play.hold = Some(Hold {
            latched: true,
            ..hold
        });
        app.latch_pitch(d);
    }
}

fn press(response: &Response) -> Option<(Source, bool)> {
    if !response.enabled() {
        return None;
    }
    let down = response.is_pointer_button_down_on();
    let click = response.clicked_by(PointerButton::Primary);
    let focused = response.has_focus();
    let pressed = response.ctx.input(|i| {
        if !i.focused
            || i.key_pressed(Key::Escape)
            || (!i.modifiers.is_none() && !i.modifiers.shift_only())
        {
            return None;
        }
        i.events.iter().rev().find_map(|event| {
            let (source, mods) = match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                    ..
                } if down || (click && response.interact_rect.contains(*pos)) => {
                    (Source::Pointer, modifiers)
                }
                Event::Key {
                    key: key @ (Key::Enter | Key::Space),
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if focused => (Source::Keyboard(response.id, *key), modifiers),
                _ => return None,
            };
            (mods.is_none() || mods.shift_only())
                .then_some((source, mods.shift || i.modifiers.shift))
        })
    });
    if matches!(pressed, Some((Source::Pointer, _))) {
        response.request_focus();
    }
    pressed
}

pub(super) fn mode(ui: &mut Ui, app: &mut Studio, d: usize) -> bool {
    let enabled = &mut app.pitch_play.enabled[d];
    ui.horizontal(|ui| {
        ui.selectable_value(enabled, false, "Hot cues");
        ui.selectable_value(enabled, true, "Pitch Play");
    });
    *enabled
}

pub(super) fn pads(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let epoch = app.deck_epoch[d];
    let cue = app.pitch_cue[d];
    let slots = app.cue_slots(d);
    let shown = slots.iter().position(|&slot| slot == cue).unwrap_or(cue);
    let stamp = app
        .timing_row(d)
        .and_then(|i| app.library.rows[i].cues.get(cue).copied().flatten())
        .map_or_else(|| "unset".to_string(), time);
    ui.horizontal(|ui| {
        let range = &mut app.pitch_play.range[d];
        ui.selectable_value(range, Range::Down, "Down");
        ui.selectable_value(range, Range::Middle, "Middle");
        ui.selectable_value(range, Range::Up, "Up");
        ui.small(format!("Cue {} · {stamp}", char::from(b'A' + shown as u8)));
    });
    let ready = s.track.is_some() && app.pending[d].is_none() && !app.held[d];
    let shifts = app.pitch_play.range[d].shifts();
    Grid::new(("pitch_pads", d, epoch))
        .spacing(vec2(5., 5.))
        .show(ui, |ui| {
            for (pad, shift) in shifts.into_iter().enumerate() {
                let active = active_pad(app, d, pad);
                let name = char::from(b'A' + pad as u8);
                let button = Button::new(format!("{name} {shift:+}"))
                    .min_size(vec2(74., 45.))
                    .fill(if active { BLUE } else { CTRL });
                let tip = format!(
                    "Hold to play at {shift:+} semitones. Shift-press selects or sets cue {name}. \
                 Press Space while holding the mouse to keep playing."
                );
                let response = ui
                    .add_enabled(ready, button)
                    .on_hover_text(tip)
                    .on_disabled_hover_text("Load a track and release Cue first.");
                handle_pad(&response, app, d, pad, Some(shift));
                if pad % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    ui.small("Shift-press a pad to select or set its cue.");
    ui.small("Hold a pad with the mouse, Space or Enter to play.");
}

pub(super) fn active_pad(app: &Studio, d: usize, pad: usize) -> bool {
    app.pitch_play.hold.is_some_and(|h| {
        h.deck == d
            && h.pad == pad
            && h.epoch == app.deck_epoch[d]
            && h.pitched == app.pitch_play.enabled[d]
    })
}

pub(super) fn handle_pad(
    response: &Response,
    app: &mut Studio,
    d: usize,
    pad: usize,
    shift: Option<i8>,
) {
    if app.pitch_play.hold.is_some() {
        return;
    }
    let Some((source, modified)) = press(response) else {
        return;
    };
    // A Performance pad now owns this deck. A later number-key release
    // must not stop the new pad.
    if app.pitch_play.digit[d].take().is_some() {
        app.release_pitch(d);
    }
    let sounding = match shift {
        Some(steps) => app.pitch_pad(d, pad, steps, modified),
        None => app.hot_pad(d, pad, modified),
    };
    if sounding {
        app.pitch_play.hold = Some(Hold {
            deck: d,
            epoch: app.deck_epoch[d],
            pad,
            source,
            latched: false,
            pitched: shift.is_some(),
        });
        response.ctx.request_repaint();
    }
}
