use super::*;
use crate::audio::{devices::Device, routing::Route};

#[cfg(test)]
mod tests;

#[derive(Clone, Default)]
struct Picker {
    devices: Vec<Device>,
    draft: Option<Route>,
    error: Option<String>,
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, rect: Rect) {
    let lost = app.audio.failed();
    if app.audible && !lost {
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
    let label = if lost {
        "Output lost"
    } else if !app.audible {
        "Audio off ▾"
    } else if app.audio.underruns() > 0 {
        "Output gaps"
    } else {
        "Audio on ▾"
    };
    let response = button(
        ui,
        rect,
        "audio_output",
        label,
        if lost { GOLD } else { ON },
        CTRL,
    )
    .on_hover_text("Choose master and headphone outputs or return to muted preview");
    let id = response.id.with("picker");
    let mut picker = ui
        .data_mut(|d| d.remove_temp::<Picker>(id))
        .unwrap_or_default();
    if Popup::menu(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(310.)
        .show(|ui| picker.show(ui, app))
        .is_some()
    {
        ui.data_mut(|d| d.insert_temp(id, picker));
    }
}

impl Picker {
    fn show(&mut self, ui: &mut Ui, app: &mut Studio) {
        ui.strong("Audio output");
        if let Some(route) = app.audio.route() {
            let channel = if route.cue {
                "Master 1–2 · Headphones 3–4"
            } else {
                "Master 1–2"
            };
            let state = if app.audio.failed() {
                "Disconnected"
            } else {
                "Current"
            };
            let name = format!("{state} · {} · {} Hz", route.device.name, route.device.rate);
            ui.add(Label::new(&name).truncate()).on_hover_text(&name);
            ui.label(channel);
        } else {
            ui.label("Muted preview");
        }
        if app.audio.failed() {
            ui.colored_label(GOLD, "Output lost. Reconnect and scan again.");
        }
        let blocker = app.output_blocker();
        if let Some(reason) = blocker {
            ui.colored_label(GOLD, reason);
        }
        ui.separator();
        ui.add_enabled_ui(blocker.is_none(), |ui| {
            if ui.button("Find outputs").clicked() {
                *self = Self::default();
                match (app.outputs.discover)() {
                    Ok(devices) => self.devices = devices,
                    Err(error) => self.error = Some(error),
                }
            }
            ScrollArea::vertical().max_height(155.).show(ui, |ui| {
                for device in &self.devices {
                    let chosen = self.draft.as_ref().is_some_and(|r| &r.device == device);
                    let name = format!("{} · {} Hz", device.name, device.rate);
                    if ui
                        .add(Button::selectable(chosen, &name).truncate())
                        .on_hover_text(&name)
                        .clicked()
                    {
                        let cue = !device.stereo
                            || app
                                .audio
                                .route()
                                .is_some_and(|r| r.device == *device && r.cue);
                        self.draft = Some(Route {
                            device: device.clone(),
                            cue,
                        });
                        self.error = None;
                    }
                }
            });
            if let Some(route) = &mut self.draft {
                ui.label("Master 1–2");
                ui.add_enabled(
                    route.device.cue && route.device.stereo,
                    Checkbox::new(&mut route.cue, "Headphones 3–4"),
                );
                ui.label("Start with hardware levels down. Decks stay paused.");
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(GOLD, error);
        }
        ui.horizontal(|ui| {
            let enable = blocker.is_none()
                && self.draft.is_some()
                && (app.audio.failed() || self.draft.as_ref() != app.audio.route());
            let apply = ui.add_enabled(enable, Button::new("Use output")).clicked();
            let mute = ui
                .add_enabled(
                    blocker.is_none() && (app.audible || app.audio.failed()),
                    Button::new("Mute output"),
                )
                .clicked();
            if apply || mute {
                let route = if apply { self.draft.as_ref() } else { None };
                match app.change_output(route) {
                    Ok(()) => ui.close(),
                    Err(error) => {
                        self.draft = None;
                        self.devices.clear();
                        self.error = Some(error);
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
    }
}
