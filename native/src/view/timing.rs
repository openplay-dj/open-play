mod octave;
mod review;
use super::{Channel, Snapshot, controls::*};
use crate::{
    media::Track,
    studio::{Studio, timing::Timing},
};
use eframe::egui::*;
pub(crate) use review::DriftCheck;

pub(super) fn ticks(p: &Painter, lane: crate::wave::Lane, s: &Channel, t: &Track, seconds: f64) {
    let rect = lane.rect;
    let p = p.with_clip_rect(rect);
    let span = seconds * f64::from(t.rate);
    if !span.is_finite() || span <= 0. {
        return;
    }
    let start = s.position - span * 0.5;
    let length = lane.along();
    let point = |time: f32, cross: f32| {
        rect.min
            + if lane.vertical {
                vec2(cross, time)
            } else {
                vec2(time, cross)
            }
    };
    let cross = if lane.vertical {
        rect.width()
    } else {
        rect.height()
    };
    let at = |frame: f64| ((frame - start) / span) as f32 * length;
    let rule = |time: f32, size: f32, stroke: (f32, Color32)| {
        p.line_segment([point(time, 0.), point(time, size)], stroke);
    };
    let caption = |pos: Pos2, label: String| {
        let text = p.layout_no_wrap(label, FontId::proportional(11.), INK);
        p.rect_filled(
            Rect::from_min_size(pos, text.size()).expand(1.),
            1.,
            Color32::BLACK,
        );
        p.galley(pos, text, INK);
    };
    let now = length * 0.5;
    if let Some(grid) = &s.grid {
        let first = grid.beat_at(start.max(0.)).ceil() as i64;
        let last = grid
            .beat_at((start + span).min(t.samples.len() as f64))
            .floor() as i64;
        let mut previous = f32::NEG_INFINITY;
        for beat in first..=last {
            let frame = grid.frame_at(beat as f64);
            if frame >= t.samples.len() as f64 || frame > start + span {
                break;
            }
            let time = at(frame);
            let strong = beat % 4 == 0;
            rule(
                time,
                cross,
                (1., Color32::from_white_alpha(if strong { 125 } else { 55 })),
            );
            rule(
                time,
                if strong { 10. } else { 5. },
                (if strong { 2. } else { 1. }, INK),
            );
            if !strong || beat < 0 || time - previous < 42. {
                continue;
            }
            let origin = if lane.vertical {
                if time < 16. || (time - now).abs() < 17. {
                    continue;
                }
                point(time - 15., 3.)
            } else {
                if time > length - 36. || (time - now).abs() < 38. {
                    continue;
                }
                point(time + 4., 1.)
            };
            caption(origin, (beat / 4 + 1).to_string());
            previous = time;
        }
        for frame in grid.marker_frames() {
            if (start..=start + span).contains(&frame) {
                let time = at(frame);
                rule(time, cross, (2., GOLD));
                p.circle_filled(point(time, 5.), 4., GOLD);
            }
        }
    }
    rule(now, cross, (2., Color32::WHITE));
    caption(
        if lane.vertical {
            point(now - 15., 3.)
        } else {
            point(now + 4., 1.)
        },
        "NOW".into(),
    );
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, snapshot: &Snapshot, body: Rect) {
    let s = &snapshot.decks[d];
    let x = body.right();
    let y = body.top() + 2.;
    let bpm = s.grid.as_ref().map_or("Grid".to_owned(), |g| {
        format!("{:.2}", g.local_bpm(s.position) * s.rate)
    });
    if button(ui, r(x - 174., y, 58., 26.), "grid", &bpm, ON, DARK)
        .on_hover_text("Playing BPM · edit the source grid")
        .clicked()
    {
        app.editor = Some((d, s.grid.as_ref().map_or(120., |g| g.local_bpm(s.position))));
    }
    if button(
        ui,
        r(x - 113., y, 59., 26.),
        "master",
        "Master",
        INK,
        if s.leader { BLUE } else { CTRL },
    )
    .on_hover_text("Set tempo reference · click again to release")
    .clicked()
    {
        let result = if s.leader {
            app.release_sync(d)
        } else {
            app.choose_master(d)
        };
        app.message = result.err().unwrap_or_default();
    }
    let warning = super::phase::sync_warning(snapshot, d, app.library.bar_sync);
    let label = if s.sync_loss.is_some() {
        "Off !"
    } else if app.midi.relative(d) && !s.leader && !s.synced {
        "REL"
    } else if !s.synced {
        "Sync"
    } else if warning.is_some() {
        "Tempo"
    } else if s.playing {
        "Synced"
    } else {
        "Armed"
    };
    if button(
        ui,
        r(x - 51., y, 51., 26.),
        "sync",
        label,
        if s.sync_loss.is_some() { GOLD } else { INK },
        if s.synced { BLUE } else { CTRL },
    )
    .on_hover_text(if let Some(reason) = s.sync_loss {
        reason
    } else if let Some(reason) = warning {
        reason
    } else if s.synced {
        "Release Sync at the current tempo"
    } else if app.midi.relative(d) && !s.leader {
        "Relative MIDI tempo. Click to sync again or restore physical pitch under Library → MIDI controls."
    } else if s.leader {
        "Sync the paired deck to this master. If empty, use the first other loaded deck."
    } else if app.library.bar_sync {
        "Match bar phase. On the first playing deck, Sync targets its partner. Short loops match tempo only."
    } else {
        "Match the playing master. On the first playing deck, Sync targets its partner."
    })
    .clicked()
    {
        let align = ui.input(|i| i.modifiers.shift_only());
        let result = if s.synced && !align {
            app.release_sync(d)
        } else {
            app.sync_deck(d)
        };
        app.message = result.err().unwrap_or_default();
    }
}

mod editor;
pub(super) use editor::editor;
