use super::*;
mod platter;
pub(super) use platter::dial;

#[derive(Default)]
pub(crate) struct Gesture(Option<Hold>);

struct Hold {
    deck: usize,
    epoch: u64,
    source: Source,
    position: f64,
    duration: f64,
    time: f64,
}

enum Source {
    Rotary(platter::Spin),
    Pointer { anchor: f64, x: f32, scale: f64 },
    Key { id: Id, key: Key },
}

impl Gesture {
    pub fn active(&self, d: usize) -> bool {
        self.0.as_ref().is_some_and(|h| h.deck == d)
    }

    pub fn forget(&mut self, d: usize) {
        if self.active(d) {
            self.0 = None;
        }
    }
}

fn direction(key: Key) -> f64 {
    match key {
        Key::ArrowLeft => -1.,
        Key::ArrowRight => 1.,
        _ => 0.,
    }
}

impl Hold {
    fn update(&mut self, ctx: &Context) -> Option<(f64, bool)> {
        let now = ctx.input(|i| i.time);
        let dt = now - self.time;
        if !dt.is_finite() || dt < 0. {
            return None;
        }
        let (position, released) = match self.source {
            Source::Pointer { anchor, x, scale } => {
                let (pos, released) = pointer(ctx)?;
                (anchor + f64::from(x - pos.x) * scale, released)
            }
            Source::Rotary(ref mut spin) => {
                let (pos, released) = pointer(ctx)?;
                (self.position + spin.turn(pos), released)
            }
            Source::Key { id, key } => {
                if dt > 0.120
                    || !ctx.memory(|m| m.has_focus(id))
                    || !ctx.input(|i| i.key_down(key) && !i.key_released(key))
                {
                    return None;
                }
                (self.position + direction(key) * dt, false)
            }
        };
        let next = position.clamp(0., self.duration);
        let speed = ((next - self.position) / dt.max(0.001)).clamp(-16., 16.);
        self.position = next;
        self.time = now;
        Some((speed, released))
    }
}

pub(super) fn release_stale(ctx: &Context, app: &mut Studio) {
    let Some(mut hold) = app.scratch.0.take() else {
        return;
    };
    let d = hold.deck;
    if app.deck_epoch[d] != hold.epoch {
        return;
    }
    if d < app.count
        && app.pending[d].is_none()
        && !app.held[d]
        && app.restore_summary().is_none()
        && ctx.input(|i| i.focused && !i.key_pressed(Key::Escape))
        && let Some((speed, released)) = hold.update(ctx)
    {
        app.scratch_to(d, hold.position, if released { 0. } else { speed });
        if !released {
            app.scratch.0 = Some(hold);
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
    }
    app.end_scratch(d);
    ctx.request_repaint();
}

fn pointer_state(response: &Response, span: f64) -> Option<Source> {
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
                    x: pos.x,
                    scale: span / f64::from(rect.width()) * if modifiers.shift { 0.1 } else { 1. },
                })
            }
            Event::Key {
                key: key @ (Key::ArrowLeft | Key::ArrowRight | Key::Space | Key::Enter),
                modifiers,
                pressed: true,
                repeat: false,
                ..
            } if focused && modifiers.is_none() && i.key_down(key) => Some(Source::Key {
                id: response.id,
                key,
            }),
            _ => None,
        })
    })
}

pub(super) fn lane(ui: &mut Ui, app: &mut Studio, area: Rect, d: usize, state: &Channel) {
    let Some(track) = &state.track else { return };
    let rect = area.shrink2(vec2(42., 1.));
    if !ui.is_enabled()
        || rect.width() <= 0.
        || app.pending[d].is_some()
        || app.held[d]
        || app.restore_summary().is_some()
    {
        return;
    }
    let id = ui.id().with(("scratch", d, app.deck_epoch[d]));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| {
        let deck = NAMES[d];
        let name=format!("Deck {deck} scratch waveform. Hold Left or Right to move, Space or Enter to hold still.");
        WidgetInfo::labeled(WidgetType::Button,true,name)
    });
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
    }
    if app.scratch.0.is_none() && ui.input(|i| i.focused && !i.key_pressed(Key::Escape)) {
        let source = pointer_state(&response, app.zoom * state.rate * (1. + state.bend));
        if let Some(mut source) = source
            && let Some(position) = app.begin_scratch(d)
        {
            let velocity = match &mut source {
                Source::Pointer { anchor, .. } => {
                    response.request_focus();
                    *anchor = position;
                    0.
                }
                Source::Key { key, .. } => direction(*key),
                Source::Rotary(_) => unreachable!("only the tempo dial starts a turn"),
            };
            app.scratch.0 = Some(Hold {
                deck: d,
                epoch: app.deck_epoch[d],
                source,
                position,
                time: ui.input(|i| i.time),
                duration: track.samples.len() as f64 / f64::from(track.rate),
            });
            app.scratch_to(d, position, velocity);
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
    let active = app.scratch.active(d);
    if active || response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            0.,
            (1.5, if active { CHANNEL[d] } else { ON }),
            StrokeKind::Inside,
        );
    }
    if active {
        response.on_hover_cursor(CursorIcon::Grabbing);
    } else {
        response.on_hover_cursor(CursorIcon::Grab)
            .on_hover_text("Drag left to advance or right to rewind · Shift for fine movement · ←/→ to scratch · Space to hold · Esc to release");
    }
}

#[cfg(test)]
mod tests;

fn pointer(ctx: &Context) -> Option<(Pos2, bool)> {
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
