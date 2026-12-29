use super::*;

pub(in crate::view) fn level_label(lufs: Option<f64>, peak: Option<f32>) -> String {
    let Some(peak) = peak else {
        return "Loudness not measured".into();
    };
    let loudness = lufs.map_or_else(
        || "No measurable loudness".into(),
        |v| format!("{v:.1} LUFS"),
    );
    let sample = if peak > 0. {
        format!("{:.1}", 20. * peak.log10())
    } else {
        "−∞".into()
    };
    format!("{loudness} · Sample peak {sample} dBFS")
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, deck: usize) {
    let Some(info) = app.gain_info(deck) else {
        return;
    };
    ui.separator();
    let mut gain = info.db;
    let use_base = info.auto && info.base.is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 88.;
        let slider = ui
            .add(
                Slider::new(&mut gain, -24.0..=24.0)
                    .step_by(0.1)
                    .suffix(" dB")
                    .text("Track gain"),
            )
            .on_hover_text(
                "Saved with this track. Affects every deck with this file. Double-click to reset.",
            );
        let reset = if use_base {
            ui.button("Reset Auto")
                .on_hover_text("Restore the measured gain for this track")
        } else {
            ui.button("0 dB")
                .on_hover_text("Restore this track to unity gain")
        };
        if reset.clicked() || slider.double_clicked() {
            if use_base {
                app.reset_auto_gain(deck);
            } else {
                app.set_track_gain(deck, 0.);
            }
        } else if slider.changed() {
            app.set_track_gain(deck, gain);
        }
    });
    ui.small(level_label(info.lufs, info.peak))
        .on_hover_text("Whole-track loudness and sample peak before track gain, trim and EQ.");
    let mut enabled = info.auto;
    let mut reference = info.reference;
    ui.horizontal(|ui| {
        ui.checkbox(&mut enabled, "Auto Gain · all decks")
            .on_hover_text(
                "Changes apply to all loaded decks. Trim and channel faders stay independent.",
            );
        let label = ui.label("Ref");
        ui.add(DragValue::new(&mut reference).range(89..=98))
            .labelled_by(label.id)
            .on_hover_text(
                "Reference 92 targets −15 LUFS. Changing it affects all decks using Auto Gain.",
            );
        ui.small(format!("{} LUFS", i16::from(reference) - 107));
    });
    if enabled != info.auto || reference != info.reference {
        app.set_auto_gain(enabled, reference);
    }
    if info.auto {
        match (info.base, info.lufs) {
            (Some(base), Some(lufs)) => {
                let target = f64::from(info.reference) - 107.;
                let limited = f64::from(base) + 0.05 < (target - lufs).min(24.);
                ui.horizontal(|ui| {
                    ui.small(format!("Auto {base:+.1} dB"));
                    if limited {
                        ui.colored_label(GOLD, "Boost limited by sample peak");
                    }
                });
            }
            _ => {
                ui.small("No measured level · using manual gain");
            }
        }
    }
}
