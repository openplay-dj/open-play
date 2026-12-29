use super::{Channel, Snapshot, controls::*};
use crate::{
    media::Track,
    studio::{Studio, timing::Timing},
};
use eframe::egui::*;

pub fn ticks(p: &Painter, rect: Rect, s: &Channel, t: &Track, zoom: f64) {
    let Some(grid) = &s.grid else { return };
    let span = zoom * t.rate as f64 * s.rate * (1. + s.bend);
    if !span.is_finite() || span <= 0. {
        return;
    }
    let start = s.position - span * 0.5;
    let first = grid.beat_at(start.max(0.)).ceil() as i64;
    let p = p.with_clip_rect(rect);
    for beat in first..first + 128 {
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

pub fn controls(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel, body: Rect) {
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
        let result = app.audio.edit(|e| {
            if s.leader {
                e.unsync(d);
                Ok(())
            } else {
                e.select_master(d)
            }
        });
        app.message = result.err().unwrap_or_default();
    }
    let label = if s.sync_loss.is_some() {
        "Off !"
    } else if !s.synced {
        "Sync"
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
    } else if s.synced {
        "Release Sync at the current tempo"
    } else {
        "Match the playing master on launch or now"
    })
    .clicked()
    {
        let result = app.audio.edit(|e| {
            if s.synced {
                e.unsync(d);
                Ok(())
            } else {
                e.sync(d)
            }
        });
        app.message = result.err().unwrap_or_default();
    }
}

pub fn editor(ctx: &Context, app: &mut Studio, s: &Snapshot) {
    let Some((d, mut bpm)) = app.editor else {
        return;
    };
    let deck = &s.decks[d];
    let Some(t) = &deck.track else {
        app.editor = None;
        return;
    };
    let Some(i) = app.timing_row(d) else {
        app.editor = None;
        app.message = "Reload the relinked track to edit its grid.".into();
        return;
    };
    let timing = &app.library.rows[i].timing;
    let mut undo = false;
    let mut open = true;
    let mut change = None;
    Window::new(format!("Beat grid  ·  {}", NAMES[d]))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            let rate = t.rate as f64;
            let at = deck.position / rate;
            ui.label(
                t.grid
                    .as_ref()
                    .map_or("No reliable pulse detected".into(), |g| {
                        format!(
                            "Estimate  {:.2} BPM   ·   pulse strength {:.0}%",
                            g.bpm,
                            100. * g.confidence
                        )
                    }),
            );
            ui.separator();
            if let Some(grid) = &deck.grid {
                ui.label(format!(
                    "{}   ·   {:.2} BPM here   ·   {:+.1} ms",
                    if !timing.markers.is_empty() {
                        "Warped"
                    } else if timing.fixed.is_some() {
                        "Fixed tempo"
                    } else {
                        "Analyzed grid"
                    },
                    grid.local_bpm(deck.position),
                    timing.shift * 1000.
                ));
                ui.horizontal(|ui| {
                    for (label, ms) in [
                        ("−10 ms", -10.),
                        ("−1 ms", -1.),
                        ("+1 ms", 1.),
                        ("+10 ms", 10.),
                    ] {
                        if ui.button(label).clicked() {
                            change = Some(Timing {
                                shift: timing.shift + ms / 1000.,
                                ..timing.clone()
                            });
                        }
                    }
                });
                if ui.button("Move nearest beat to playhead").clicked() {
                    let nearest = grid.frame_at(grid.beat_at(deck.position).round());
                    change = Some(Timing {
                        shift: timing.shift + at - nearest / rate,
                        ..timing.clone()
                    });
                }
            }
            ui.horizontal(|ui| {
                let caption = ui.label("New BPM");
                ui.add(
                    DragValue::new(&mut bpm)
                        .range(30.0..=300.)
                        .fixed_decimals(2)
                        .speed(0.01)
                        .suffix(" BPM"),
                )
                .labelled_by(caption.id);
                if ui.button("Set fixed grid here").clicked() {
                    change = Some(Timing {
                        fixed: Some(bpm),
                        anchor: at,
                        ..Default::default()
                    });
                }
            });
            ui.separator();
            if let Some(grid) = &deck.grid {
                let nearest = grid.frame_at(grid.beat_at(deck.position).round());
                let target = nearest / rate;
                ui.horizontal(|ui| {
                    let can_add = nearest < t.samples.len() as f64 && timing.can_insert(target);
                    if ui
                        .add_enabled(can_add, Button::new("Add warp marker"))
                        .on_hover_text(
                            "Use source tempo from the nearest beat until the next marker",
                        )
                        .clicked()
                    {
                        change = timing.with_marker(target, bpm);
                    }
                    ui.label(format!("Nearest beat   {target:.3} s"));
                });
            }
            if !timing.markers.is_empty() {
                ui.small("Each marker sets the tempo until the next one.");
                let row_height = ui.spacing().interact_size.y;
                ScrollArea::vertical().max_height(116.).show_rows(
                    ui,
                    row_height,
                    timing.markers.len(),
                    |ui, rows| {
                        for index in rows {
                            let marker = &timing.markers[index];
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{:.3} s   ·   {:.2} BPM",
                                    marker.seconds + timing.shift,
                                    marker.bpm
                                ));
                                if ui
                                    .button("Set BPM")
                                    .on_hover_text("Apply the source tempo above to this marker")
                                    .clicked()
                                {
                                    let mut next = timing.clone();
                                    next.markers[index].bpm = bpm;
                                    change = Some(next);
                                }
                                if ui.button("Remove").clicked() {
                                    let mut next = timing.clone();
                                    next.markers.remove(index);
                                    change = Some(next);
                                }
                            });
                        }
                    },
                );
                if ui.button("Clear warp markers").clicked() {
                    change = Some(Timing {
                        markers: vec![],
                        ..timing.clone()
                    });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                undo = ui
                    .add_enabled(
                        app.library.rows[i].previous_timing.is_some(),
                        Button::new("Undo last edit"),
                    )
                    .clicked();
                if ui.button("Restore analysis").clicked() {
                    change = Some(Timing::default());
                }
            });
            ui.small("Affects all decks loaded with this file.");
        });
    app.editor = open.then_some((d, bpm));
    if undo {
        app.undo_grid(d);
    } else if let Some(edit) = change {
        app.change_grid(d, edit);
    }
}
