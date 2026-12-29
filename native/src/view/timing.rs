mod review;
use super::{Channel, Snapshot, controls::*};
use crate::{
    media::Track,
    studio::{Studio, timing::Timing},
};
use eframe::egui::*;
pub(crate) use review::DriftCheck;

pub(super) fn ticks(p: &Painter, rect: Rect, s: &Channel, t: &Track, zoom: f64) {
    let Some(grid) = &s.grid else { return };
    let span = zoom * t.rate as f64 * s.rate * (1. + s.bend);
    if !span.is_finite() || span <= 0. {
        return;
    }
    let start = s.position - span * 0.5;
    let first = grid.beat_at(start.max(0.)).ceil() as i64;
    let p = p.with_clip_rect(rect);
    // Wide pitch ranges can put more than 128 beats inside a 16-second lane.
    let last = grid
        .beat_at((start + span).min(t.samples.len() as f64))
        .floor() as i64;
    for beat in first..=last {
        let frame = grid.frame_at(beat as f64);
        if frame >= t.samples.len() as f64 || frame > start + span {
            break;
        }
        let x = rect.left() + ((frame - start) / span) as f32 * rect.width();
        let strong = beat % 4 == 0;
        p.vline(
            x,
            rect.y_range(),
            (1., Color32::from_white_alpha(if strong { 125 } else { 55 })),
        );
        p.vline(
            x,
            rect.top()..=rect.top() + if strong { 10. } else { 5. },
            (if strong { 2. } else { 1. }, INK),
        );
    }
    for frame in grid.marker_frames() {
        if (start..=start + span).contains(&frame) {
            let x = rect.left() + ((frame - start) / span) as f32 * rect.width();
            p.vline(x, rect.y_range(), (2., GOLD));
            p.circle_filled(pos2(x, rect.top() + 5.), 4., GOLD);
        }
    }
    p.vline(rect.center().x, rect.y_range(), (2., Color32::WHITE));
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
    } else if app.library.bar_sync {
        "Match the master’s four-beat grid on launch or now. Short loops match tempo only."
    } else {
        "Match the playing master on launch or now"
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
