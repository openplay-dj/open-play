mod gain;
pub(super) use gain::level_label;
mod settings;
#[cfg(test)]
mod tests;
use super::{Snapshot, controls::*};
use crate::{engine::Route, studio::Studio};
use eframe::egui::*;

pub fn mixer(ui: &mut Ui, app: &mut Studio, area: Rect, snap: &Snapshot) {
    let w = area.width() / app.count as f32;
    ui.painter().rect_filled(area, 0., PANEL);
    let order: &[usize] = if app.count == 4 {
        &[2, 0, 1, 3]
    } else {
        &[0, 1]
    };
    for (col, &d) in order.iter().enumerate() {
        ui.push_id(("mixer", d), |ui| {
            let x = area.left() + w * (col as f32 + 0.5);
            let y = area.top();
            let color = CHANNEL[d];
            let strip = r(x - w / 2. + 3., y + 2., w - 6., 24.);
            channel_controls(ui, app, d, strip, snap);
            let rows = if snap.mixer.filters { 4. } else { 3. };
            let h = ((area.height() - 146.) / rows).clamp(36., 58.);
            for (i, name) in ["LOW", "MID", "HIGH"].iter().enumerate() {
                let mut db = snap.decks[d].eq[i];
                if dial(
                    ui,
                    r(x - w / 2. + 3., y + 55. + h * (2 - i) as f32, w - 6., h),
                    Dial::Eq(NAMES[d], name, snap.mixer.eq_boost()),
                    &mut db,
                    color,
                ) {
                    app.audio.edit(|e| e.decks[d].eq[i] = db);
                }
            }
            if snap.mixer.filters {
                let mut filter = snap.decks[d].filter;
                let area = r(strip.left(), y + 55. + 3. * h, strip.width(), h);
                if dial(ui, area, Dial::Filter(NAMES[d]), &mut filter, color) {
                    app.audio.edit(|e| e.decks[d].filter = filter);
                }
            }
            let cue = r(strip.left(), y + 57. + rows * h, strip.width(), 24.);
            super::monitor::channel(ui, app, d, cue, snap.decks[d].headphone);
            let top = cue.bottom() + 3.;
            let bottom = area.bottom() - 7.;
            let mut gain = snap.decks[d].gain;
            if fader(
                ui,
                r(x - 17., top, 27., bottom - top),
                "Channel level",
                &mut gain,
                0.8,
                color,
            ) {
                app.audio.edit(|e| e.decks[d].gain = gain);
            }
            let peak = snap.decks[d].peak;
            let full = r(x + 14., top + 4., 3., bottom - top - 8.);
            ui.painter().rect_filled(full, 0., CTRL);
            let mut lit = full;
            lit.min.y = full.bottom() - full.height() * peak.min(1.).sqrt();
            ui.painter()
                .rect_filled(lit, 0., if peak > 1. { GOLD } else { color });
        });
    }
}

pub(super) fn side_label(s: &Snapshot, count: usize, left: bool) -> String {
    if s.mixer.disabled {
        return "THRU".into();
    }
    let side = usize::from(left == s.mixer.reverse);
    let mut labels = String::new();
    for (i, &name) in NAMES[..count].iter().enumerate() {
        if s.decks[i].route.side(i) == Some(side) {
            labels.push_str(name);
        }
    }
    if labels.is_empty() {
        labels.push('–');
    }
    labels
}

fn channel_controls(ui: &mut Ui, app: &mut Studio, d: usize, strip: Rect, snap: &Snapshot) {
    let s = &snap.decks[d];
    let name = NAMES[d];
    let side = match s.route.side(d) {
        Some(0) => "Left",
        Some(_) => "Right",
        None => "Thru",
    };
    let header = button(
        ui,
        strip,
        "routing",
        &format!("{name}  ▾"),
        CHANNEL[d],
        CTRL,
    )
    .on_hover_text(format!(
        "Deck {name} · Trim {:+.1} dB · {side} · Track gain and mixer settings",
        s.trim_db
    ));
    Popup::menu(&header)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(if s.track.is_some() { 324. } else { 272. })
        .show(|ui| {
            ui.label(
                RichText::new(format!("Deck {name}"))
                    .strong()
                    .color(CHANNEL[d]),
            );
            let mut trim = s.trim_db;
            ui.horizontal(|ui| {
                ui.add(
                    Slider::new(&mut trim, -12.0..=12.0)
                        .step_by(0.1)
                        .suffix(" dB")
                        .text("Trim"),
                );
                if ui.button("Reset").clicked() {
                    trim = 0.;
                }
            });
            if trim != s.trim_db {
                app.audio.edit(|e| e.decks[d].trim_db = trim);
            }
            if s.track.is_some() {
                ui.push_id(("track gain", app.deck_epoch[d]), |ui| {
                    gain::controls(ui, app, d);
                });
            }
            ui.label("Crossfader assignment");
            ui.horizontal(|ui| {
                let auto = if d.is_multiple_of(2) {
                    "Auto (L)"
                } else {
                    "Auto (R)"
                };
                for (route, label) in [
                    (Route::Auto, auto),
                    (Route::Left, "Left"),
                    (Route::Right, "Right"),
                    (Route::Thru, "Thru"),
                ] {
                    if ui.selectable_label(s.route == route, label).clicked() {
                        app.set_route(d, route);
                    }
                }
            });
            ui.separator();
            settings::global(ui, app, snap);
        });

    let rect = strip.translate(vec2(0., 27.));
    let response = ui.interact(rect, ui.id().with("mute"), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Checkbox,
            true,
            s.muted,
            format!("Mute deck {name}"),
        )
    });
    let (label, fg, bg) = if s.muted {
        ("Muted", DARK, GOLD)
    } else {
        ("Mute", INK, CTRL)
    };
    ui.painter().rect_filled(rect, 3., bg);
    if response.has_focus() || response.hovered() {
        ui.painter()
            .rect_stroke(rect, 3., (1.5, INK), StrokeKind::Inside);
    }
    text(ui, rect.center(), Align2::CENTER_CENTER, label, 13., fg);
    if response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if s.muted {
            "Unmute · playback and Sync have continued"
        } else {
            "Mute output · keep playback, Sync and meter running"
        })
        .clicked()
    {
        app.audio.edit(|e| e.decks[d].muted = !s.muted);
    }
}
