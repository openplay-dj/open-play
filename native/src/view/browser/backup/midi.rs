use super::*;
use crate::studio::midi::{Input, Mapping, sources};

#[derive(Default, Clone)]
struct Picker {
    sources: Vec<(String, String)>,
    mapping: Mapping,
    status: String,
}

impl Picker {
    fn select(&mut self, ui: &mut Ui, app: &mut Studio) {
        ui.radio_value(
            &mut self.mapping,
            Mapping::Hercules,
            "Hercules Inpulse 300 MK2 · A/B",
        );
        ui.radio_value(
            &mut self.mapping,
            Mapping::PitchBend,
            "Pitch bend · channels 1–4 → A–D",
        );
        if ui.button("Scan MIDI inputs").clicked() {
            self.sources.clear();
            self.status.clear();
            match sources() {
                Ok(list) if list.is_empty() => self.status = "No MIDI inputs found.".into(),
                Ok(list) => self.sources = list,
                Err(reason) => self.status = reason,
            }
        }
        ScrollArea::vertical().max_height(136.).show(ui, |ui| {
            for (id, name) in &self.sources {
                if ui
                    .push_id(id, |ui| ui.button(format!("Connect · {name}")))
                    .inner
                    .clicked()
                {
                    match Input::connect(id, name, self.mapping, ui.ctx().clone()) {
                        Ok(input) => {
                            app.midi.select(Some(input));
                            self.status.clear();
                            self.sources.clear();
                            break;
                        }
                        Err(reason) => self.status = reason,
                    }
                }
            }
        });
    }

    fn controls(&mut self, ui: &mut Ui, app: &mut Studio) {
        let Some(input) = app.midi.active() else {
            return self.select(ui, app);
        };
        ui.label(format!("Selected input · {}", input.name));
        let decks = app.count.min(input.mapping.decks());
        for (d, name) in NAMES.iter().enumerate().take(decks) {
            if app.midi.relative(d) && ui.button(format!("Deck {name} · Restore physical pitch"))
                .on_hover_text("Speed may change immediately. Without a known position, the next fader message takes over.")
                .clicked() {
                self.status = app.release_sync(d).err().unwrap_or_default();
            }
        }
        if ui.button("Disconnect").clicked() {
            app.midi.select(None);
            self.status = "Disconnected. Deck speeds unchanged.".into();
        }
    }
}

pub(super) fn open(ui: &Ui, opener: Id) {
    ui.data_mut(|d| d.insert_temp(opener.with("tempo input"), Picker::default()));
    ui.ctx().request_repaint();
}

pub(super) fn panel(ui: &Ui, app: &mut Studio, opener: &Response) -> bool {
    let id = opener.id.with("tempo input");
    let Some(mut picker) = ui.data(|d| d.get_temp::<Picker>(id)) else {
        return false;
    };
    let modal = Modal::new(id).show(ui.ctx(), |ui| {
        ui.set_width(420.);
        ui.heading("MIDI tempo");
        ui.label("Choose one input for this session. Play, Cue and MIDI output stay off.");
        ui.separator();
        picker.controls(ui, app);
        if !picker.status.is_empty() {
            ui.label(&picker.status);
        }
        ui.separator();
        ui.label("While linked, moving a fader changes group tempo. Releasing Sync keeps relative control of that deck until you restore physical pitch.");
        ui.button("Close").clicked()
    });
    if modal.inner || modal.should_close() {
        ui.data_mut(|d| d.remove::<Picker>(id));
        opener.request_focus();
    } else {
        ui.data_mut(|d| d.insert_temp(id, picker));
    }
    true
}
