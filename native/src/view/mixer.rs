use super::{Snapshot, controls::*};
use crate::studio::Studio;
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
            text(
                ui,
                pos2(x, y + 14.),
                Align2::CENTER_CENTER,
                NAMES[d],
                15.,
                color,
            );
            let h = ((area.height() - 90.) / 3.).min(58.);
            for (i, name) in ["LOW", "MID", "HIGH"].iter().enumerate() {
                let mut db = snap.decks[d].eq[i];
                if dial(
                    ui,
                    r(x - w / 2. + 3., y + 26. + h * (2 - i) as f32, w - 6., h),
                    name,
                    &mut db,
                    color,
                ) {
                    app.audio.edit(|e| e.decks[d].eq[i] = db);
                }
            }
            let top = y + 28. + 3. * h;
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
