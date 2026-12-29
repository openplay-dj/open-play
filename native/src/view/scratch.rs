use super::*;
use crate::wave::Lane;
mod input;
mod platter;
use input::{pointer, pointer_state};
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
    Pointer {
        anchor: f64,
        origin: Pos2,
        scale: f64,
        vertical: bool,
    },
    Key {
        id: Id,
        key: Key,
        vertical: bool,
    },
}

impl Source {
    fn stale_axis(&self, current: bool) -> bool {
        match self {
            Self::Pointer { vertical, .. } | Self::Key { vertical, .. } => *vertical != current,
            Self::Rotary(_) => false,
        }
    }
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
        Key::ArrowLeft | Key::ArrowUp => -1.,
        Key::ArrowRight | Key::ArrowDown => 1.,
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
            Source::Pointer {
                anchor,
                origin,
                scale,
                vertical,
            } => {
                let (pos, released) = pointer(ctx)?;
                let delta = origin - pos;
                let offset = if vertical { delta.y } else { delta.x };
                (anchor + f64::from(offset) * scale, released)
            }
            Source::Rotary(ref mut spin) => {
                let (pos, released) = pointer(ctx)?;
                (self.position + spin.turn(pos), released)
            }
            Source::Key { id, key, .. } => {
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
        && !hold.source.stale_axis(app.library.vertical_waves)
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

pub(super) fn lane(ui: &mut Ui, app: &mut Studio, lane: Lane, d: usize, state: &Channel) {
    let Some(track) = &state.track else { return };
    let rect = lane.rect;
    // The header can switch axes later in the same frame as release_stale.
    if app
        .scratch
        .0
        .as_ref()
        .is_some_and(|h| h.deck == d && h.source.stale_axis(lane.vertical))
    {
        app.end_scratch(d);
    }
    if !ui.is_enabled()
        || !rect.is_positive()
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
        let arrows = if lane.vertical {
            "Up or Down"
        } else {
            "Left or Right"
        };
        let name = format!(
            "Deck {deck} scratch waveform. Hold {arrows} to move, Space or Enter to hold still."
        );
        WidgetInfo::labeled(WidgetType::Button, true, name)
    });
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: lane.vertical,
                    ..Default::default()
                },
            )
        });
    }
    if app.scratch.0.is_none() && ui.input(|i| i.focused && !i.key_pressed(Key::Escape)) {
        let source = pointer_state(&response, lane, app.zoom * state.rate * (1. + state.bend));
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
            .on_hover_text(if lane.vertical {
                "Drag up to advance or down to rewind · Shift for fine movement · ↑/← earlier · ↓/→ later · Space to hold · Esc to release"
            }else{
                "Drag left to advance or right to rewind · Shift for fine movement · ←/→ to scratch · Space to hold · Esc to release"
            });
    }
}

#[cfg(test)]
mod tests;
