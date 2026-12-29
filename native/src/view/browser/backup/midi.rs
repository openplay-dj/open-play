use super::*;
use crate::studio::midi::{BackwardNote, Mapping, sources};

#[derive(Default, Clone)]
struct Picker {
    sources: Vec<(String, String)>,
    mapping: Mapping,
    assign_backward: bool,
    channel: String,
    note: String,
    status: String,
}

impl Picker {
    fn select(&mut self, ui: &mut Ui, app: &mut Studio) {
        ui.radio_value(
            &mut self.mapping,
            Mapping::Hercules,
            "Hercules Inpulse 300 MK2 · Tempo and Sync only",
        );
        ui.radio_value(
            &mut self.mapping,
            Mapping::HerculesTransport,
            "Hercules Inpulse 300 MK2 · Tempo and deck controls",
        );
        ui.radio_value(
            &mut self.mapping,
            Mapping::HerculesMixer,
            "Hercules Inpulse 300 MK2 · Decks, mixer and library",
        );
        ui.radio_value(
            &mut self.mapping,
            Mapping::PitchBend,
            "Pitch bend · channels 1–4 → A–D",
        );
        if matches!(
            self.mapping,
            Mapping::HerculesTransport | Mapping::HerculesMixer
        ) {
            ui.label("Enables Play, Cue, loops and shifted controls on A/B. Play can start audio.");
        }
        if self.mapping == Mapping::HerculesMixer {
            ui.label("Move mixer controls through their displayed positions to take over. Load replaces a paused deck. Jog wheels can scratch. Shift + Hot Cue clears a cue.");
            ui.checkbox(&mut self.assign_backward, "Assign Library backward");
            if self.assign_backward {
                ui.label("Use a spare button to fold or expand a parent crate. Elsewhere it switches between tracks and crates.");
                ui.horizontal(|ui| {
                    for (label, text) in [
                        ("Channel (1–16)", &mut self.channel),
                        ("Note (0–127)", &mut self.note),
                    ] {
                        let caption = ui.label(label);
                        ui.add(TextEdit::singleline(text).desired_width(42.).char_limit(3))
                            .labelled_by(caption.id);
                    }
                });
            }
        }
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
                    let backward = if self.mapping == Mapping::HerculesMixer && self.assign_backward
                    {
                        match BackwardNote::parse(&self.channel, &self.note) {
                            Ok(key) => Some(key),
                            Err(reason) => {
                                self.status = reason;
                                break;
                            }
                        }
                    } else {
                        None
                    };
                    match app
                        .midi
                        .connect(id, name, self.mapping, backward, ui.ctx().clone())
                    {
                        Ok(()) => {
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
        ui.label(match input.mapping {
            Mapping::HerculesMixer => "Decks A/B, mixer and library active. Play can start audio.",
            Mapping::HerculesTransport => "Deck controls active on A/B, including Play and Cue.",
            Mapping::Hercules => "Tempo and Sync only on A/B.",
            Mapping::PitchBend => "Pitch bend on channels 1–4.",
        });
        let decks = app.count.min(input.mapping.decks());
        if input.mapping == Mapping::HerculesMixer {
            if let Some(key) = input.backward {
                ui.label(format!("Library backward · {key}"));
            }
            ui.checkbox(
                &mut app.midi.full_loop_pads,
                "Use all eight Auto Loop and Roll pads",
            )
            .on_hover_text("Off assigns pads 5–8 to jump back, halve, double and jump forward.");
            ui.horizontal(|ui|{
                for (d,name) in NAMES.iter().enumerate().take(decks) {
                    let mut vinyl=app.midi.vinyl(d);
                    if ui.checkbox(&mut vinyl,format!("Deck {name} Vinyl"))
                        .on_hover_text("Scratch with platter touch. Disable to bend during playback. Shift + touch scratches at 4× speed.")
                        .changed(){
                        app.toggle_vinyl(d);
                    }
                }
            });
        }
        for (d, name) in NAMES.iter().enumerate().take(decks) {
            if app.midi.relative(d) && ui.button(format!("Deck {name} · Restore physical pitch"))
                .on_hover_text("Speed may change immediately. Without a known position, the next fader message takes over.")
                .clicked() {
                self.status = app.release_sync(d).err().unwrap_or_default();
            }
        }
        if ui.button("Disconnect").clicked() {
            app.disconnect_midi();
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
        ui.heading("MIDI controls");
        ui.label("Choose one input for this session. MIDI output stays off.");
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
