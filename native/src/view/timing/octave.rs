use super::*;

pub(super) fn controls(ui: &mut Ui, timing: &Timing, track: &Track, epoch: u64) -> Option<Timing> {
    let detected = track.grid.as_ref().map(|grid| grid.bpm);
    let base = timing.base_bpm(detected)?;
    let mut edit = None;
    ui.push_id(("pulse", epoch), |ui| {
        ui.horizontal(|ui| {
            ui.label(format!("Base {base:.2} BPM"));
            for (label, factor) in [("½ BPM", 0.5), ("×2 BPM", 2.)] {
                let target = base * factor;
                ui.add_enabled_ui((30.0..=300.).contains(&target), |ui| {
                    ui.menu_button(label, |ui| {
                        ui.label("Changes all loaded copies and linked tempo.");
                        if !timing.markers.is_empty() {
                            ui.label("Warp markers keep their times and tempos.");
                        }
                        if ui.button(format!("Apply {target:.2} BPM")).clicked() {
                            edit = timing.scale_base(detected, factor > 1.);
                            ui.close();
                        }
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                    });
                })
                .response
                .on_disabled_hover_text("Base tempo must stay within 30–300 BPM.");
            }
        });
    });
    edit
}
