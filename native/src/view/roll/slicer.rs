use super::*;

pub(super) const LABELS: [&str; PADS] = [
    "Slice 1", "Slice 2", "Slice 3", "Slice 4", "Slice 5", "Slice 6", "Slice 7", "Slice 8",
];

#[derive(Clone, Copy)]
pub(super) struct Settings {
    pub enabled: bool,
    pub domain: u8,
    pub divisor: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            domain: 8,
            divisor: 1,
        }
    }
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, ready: bool) {
    let fixed = app.audio.edit(|e| e.decks[d].slice_domain());
    let settings = &mut app.rolls.slicer[d];
    if let Some(domain) = fixed {
        settings.domain = domain;
    }
    let toggle = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.add_enabled_ui(ready, |ui| {
            let label = ui.label("Domain");
            ComboBox::from_id_salt(("domain", d))
                .width(54.)
                .selected_text(settings.domain.to_string())
                .show_ui(ui, |ui| {
                    for size in [2, 4, 8, 16, 32, 64] {
                        ui.selectable_value(&mut settings.domain, size, size.to_string());
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text("Number of beats split across the eight pads")
                .on_disabled_hover_text("Release the pad to resize.");
        });
        ui.add_enabled_ui(ready, |ui| {
            let label = ui.label("Quantize");
            let fraction = |n| match n {
                1 => "1",
                2 => "1/2",
                4 => "1/4",
                _ => "1/8",
            };
            ComboBox::from_id_salt(("slice-length", d))
                .width(58.)
                .selected_text(fraction(settings.divisor))
                .show_ui(ui, |ui| {
                    for n in [1, 2, 4, 8] {
                        ui.selectable_value(&mut settings.divisor, n, fraction(n));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text("Repeat this fraction of the selected slice");
        });
        ui.add_enabled(ready, Button::new("Slicer Loop").selected(fixed.is_some()))
            .on_hover_text("Loop this domain instead of advancing to the next eight slices")
            .clicked()
    });
    if toggle.inner || fixed.is_some_and(|size| size != settings.domain) {
        let domain = settings.domain;
        app.edit_slice_loop(d, domain);
    }
}
