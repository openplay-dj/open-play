use super::*;

pub(super) fn global(ui: &mut Ui, app: &mut Studio, snap: &Snapshot) {
    let mut settings = snap.mixer;
    ui.strong("Mixer · all decks");
    let mut changed = ui
        .checkbox(&mut settings.filters, "Channel filters")
        .on_hover_text("Show and enable each channel’s filter. Turn off to bypass all filters.")
        .changed();
    changed |= ui.checkbox(&mut settings.mono, "Mono output")
        .on_hover_text("Average left and right for speakers and the master in headphones. Recording and channel cues stay stereo.")
        .changed();
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("EQ boost");
        for (high, label) in [(false, "+6 dB"), (true, "+12 dB")] {
            changed |= ui
                .selectable_value(&mut settings.boost_12_db, high, label)
                .on_hover_text("Change positive EQ gain on every deck. Cuts stay unchanged.")
                .changed();
        }
    });
    ui.label("Crossfader curve");
    ui.horizontal(|ui| {
        for (power, constant, label) in [
            (false, false, "Linear"),
            (true, false, "Power"),
            (false, true, "Constant power"),
        ] {
            let selected = (settings.power, settings.equal_power) == (power, constant);
            if ui.selectable_label(selected, label).clicked() && !selected {
                settings.power = power;
                settings.equal_power = constant;
                changed = true;
            }
        }
    });
    ui.add_enabled_ui(!settings.equal_power, |ui| {
        changed |= curve(ui, "Amount", &mut settings.amount);
    });
    ui.horizontal(|ui| {
        changed |= ui
            .checkbox(&mut settings.reverse, "Reverse")
            .on_hover_text("Swap the left and right sides of the crossfader")
            .changed();
        changed |= ui
            .checkbox(&mut settings.disabled, "Bypass")
            .on_hover_text("Send all channels through at full crossfader gain")
            .changed();
    });
    ui.separator();
    changed |= curve(ui, "Upfader curve", &mut settings.upfader);
    if changed {
        app.mixer_settings(settings);
    }
}

fn curve(ui: &mut Ui, label: &str, value: &mut f32) -> bool {
    let mut pct = *value * 100.;
    let response = ui.add(
        Slider::new(&mut pct, 0.0..=100.)
            .step_by(1.)
            .suffix("%")
            .text(label),
    );
    if response.double_clicked() {
        *value = 0.5;
    } else if response.changed() {
        *value = pct * 0.01;
    } else {
        return false;
    }
    true
}
