use super::*;
use crate::studio::analysis::{Options, WINDOW_SECONDS};

#[derive(Clone)]
struct Draft {
    selected: Option<usize>,
    visible: bool,
    rows: table::Rows,
    all: bool,
    options: Options,
    seconds: u16,
}

pub(super) fn open(ui: &Ui, opener: Id) {
    ui.data_mut(|d| d.insert_temp(opener.with("analyze"), true));
    ui.ctx().request_repaint();
}

pub(super) fn is_open(ui: &Ui, opener: Id) -> bool {
    ui.data(|d| {
        d.get_temp::<bool>(opener.with("analyze"))
            .unwrap_or_default()
    })
}

pub(super) fn session_id() -> Id {
    Id::new("library analysis fields")
}

impl Draft {
    fn new(ui: &Ui, app: &Studio, rows: &table::Rows) -> Self {
        let selected = ui
            .data(|d| d.get_temp::<usize>(row::selection_id()))
            .filter(|&i| i < app.library.rows.len());
        let visible = selected.is_some_and(|id| (0..rows.len()).any(|i| rows.row(i) == id));
        let options = ui
            .data(|d| d.get_temp::<Options>(session_id()))
            .unwrap_or_else(|| app.library.import_analysis.fields());
        Self {
            selected,
            visible,
            rows: rows.clone(),
            all: selected.is_none(),
            seconds: options.window_seconds.unwrap_or(180),
            options,
        }
    }

    fn scope(&mut self, ui: &mut Ui, app: &Studio) {
        let all = self.all;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(self.selected.is_some(), |ui| {
                ui.radio_value(&mut self.all, false, "Selected track");
            });
            ui.add_enabled_ui(!self.rows.is_empty(), |ui| {
                ui.radio_value(&mut self.all, true, "All results");
                ui.small(self.rows.len().to_string());
            });
        });
        if all != self.all {
            self.options.replace_key = false;
            self.options.replace_tempo = false;
        }
        if self.all {
            ui.small("Includes matching tracks beyond the current scroll position.");
        } else if let Some(row) = self.selected.and_then(|id| app.library.rows.get(id)) {
            ui.add(Label::new(table::track_name(row).into_owned()).truncate())
                .on_hover_text(row.path.display().to_string());
            if !self.visible {
                ui.colored_label(GOLD, "Selection is outside the current results.");
            }
        }
    }

    fn fields(&mut self, ui: &mut Ui) -> bool {
        let opts = &mut self.options;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut opts.tempo, "BPM and beat grid").changed() {
                opts.replace_tempo = false;
            }
            if ui.checkbox(&mut opts.key, "Key").changed() {
                opts.replace_key = false;
            }
            ui.checkbox(&mut opts.level, "Loudness")
                .on_hover_text("Measure integrated loudness and sample peak for Auto Gain.");
        });
        ui.add_enabled_ui(opts.tempo, |ui| {
            ui.horizontal(|ui| {
                let min = ui.label("Min BPM");
                ui.add(DragValue::new(&mut opts.range.min).range(30..=299))
                    .labelled_by(min.id);
                let max = ui.label("Max BPM");
                ui.add(DragValue::new(&mut opts.range.max).range(31..=300))
                    .labelled_by(max.id);
                if ui.small_button("Reset range").clicked() {
                    opts.range = Default::default();
                }
            });
        });
        ui.add_enabled_ui(opts.tempo || opts.key, |ui| {
            ui.horizontal(|ui| {
                let caption = ui.label("BPM / key");
                let mut limited = opts.window_seconds.is_some();
                ui.radio_value(&mut limited, false, "Full track")
                    .labelled_by(caption.id);
                ui.radio_value(&mut limited, true, "First")
                    .labelled_by(caption.id);
                ui.add_enabled(
                    limited,
                    DragValue::new(&mut self.seconds)
                        .range(WINDOW_SECONDS)
                        .suffix(" s"),
                )
                .labelled_by(caption.id)
                .on_hover_text(
                    "Analyze the first 6 to 1800 seconds, or the whole track if shorter.",
                );
                opts.window_seconds = limited.then_some(self.seconds);
            });
        });
        ui.small("Partial estimates can miss later changes. Loudness and previews always cover the full track.");
        ui.separator();
        ui.small("Fill missing values by default. Replace saved values for this run only.");
        ui.horizontal(|ui| {
            ui.add_enabled(
                opts.tempo,
                Checkbox::new(&mut opts.replace_tempo, "Replace saved BPM"),
            );
            ui.add_enabled(
                opts.key,
                Checkbox::new(&mut opts.replace_key, "Replace saved key"),
            );
        });
        ui.small("Loaded and locked tracks are skipped. Manual grids, manual keys and music files stay unchanged.");
        if !opts.tempo && !opts.key && !opts.level {
            ui.colored_label(GOLD, "Choose BPM, key or loudness.");
            false
        } else if opts.tempo && !opts.range.valid() {
            ui.colored_label(GOLD, "Minimum BPM must be below maximum BPM.");
            false
        } else {
            true
        }
    }
}

pub(super) fn dialog(ui: &Ui, app: &mut Studio, opener: Id, rows: &table::Rows) {
    let id = opener.with("analysis draft");
    // Import and Autoplay can change the list while this dialog is open.
    // Keep the exact row identities the DJ reviewed, including offscreen rows.
    let mut draft = ui
        .data(|d| d.get_temp::<Draft>(id))
        .unwrap_or_else(|| Draft::new(ui, app, rows));
    let modal = Modal::new(id).show(ui.ctx(), |ui| {
        ui.set_width(398.);
        ui.heading("Analyze tracks");
        draft.scope(ui, app);
        ui.separator();
        let valid = draft.fields(ui);
        let settings = ui
            .add_enabled(valid, Button::new("Save import fields"))
            .on_hover_text(
                "Save fields, BPM range and analysis duration for future imports. Replacement choices apply only to Analyze.",
            )
            .clicked();
        let scope = if draft.all {
            !draft.rows.is_empty()
        } else {
            draft.selected.is_some()
        };
        ui.horizontal(|ui| {
            let cancel = ui.button("Cancel");
            if ui.is_sizing_pass() {
                cancel.request_focus();
            }
            let run = ui.add_enabled(valid && scope, Button::new("Analyze"));
            (cancel.clicked(), run.clicked(), settings)
        })
        .inner
    });
    let (cancel, run, settings) = modal.inner;
    let cancel = cancel || modal.should_close();
    if !cancel && !run && !settings {
        ui.data_mut(|d| d.insert_temp(id, draft));
        return;
    }
    if settings && !cancel {
        app.library.import_analysis.save_fields(draft.options);
        app.mark_settings_dirty();
        ui.data_mut(|d| d.remove::<Options>(session_id()));
        app.message = "Import fields saved. Existing tracks are unchanged.".into();
    } else if run && !cancel {
        let options = draft.options;
        if draft.all {
            app.analyze_rows((0..draft.rows.len()).map(|i| draft.rows.row(i)), options);
        } else if let Some(i) = draft.selected {
            app.analyze_rows([i], options);
        }
        let session = Options {
            replace_key: false,
            replace_tempo: false,
            ..options
        };
        ui.data_mut(|d| d.insert_temp(session_id(), session));
    }
    ui.data_mut(|d| {
        d.remove::<Draft>(id);
        d.remove::<bool>(opener.with("analyze"));
    });
    ui.memory_mut(|m| m.request_focus(opener));
    ui.ctx().request_repaint();
}
