use super::*;
use crate::library::ScratchSlot;

pub(super) fn panel(ui: &mut Ui, app: &mut Studio, d: usize, playing: bool) {
    let selection = browser::scratch_selection(ui);
    ui.horizontal(|ui| {
        for (index, letter) in NAMES.iter().enumerate() {
            ui.selectable_value(&mut app.scratch_bank, index, format!("Bank {letter}"));
        }
        ui.separator();
        if let Some(track) = selection.and_then(|i| app.library.rows.get(i)) {
            ui.add(Label::new(format!("Selected · {}", browser::scratch_title(track))).truncate())
                .on_hover_text(track.path.display().to_string());
        } else {
            ui.small("Select a library track to assign or drop its title onto a slot.");
        }
    });
    let bank = app.scratch_bank;
    for (pad, slot) in app.library.scratch_banks[bank].into_iter().enumerate() {
        ui.push_id((bank, pad, d, app.deck_epoch[d]), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.spacing_mut().item_spacing.x = 6.;
                row(ui, app, d, playing, pad, slot, selection);
            });
        });
    }
    if playing {
        ui.colored_label(GOLD, format!("Pause deck {} to load a slot.", NAMES[d]));
    } else {
        ui.small(format!("Load into deck {} paused. Shift-click Load to return to its previous track and position.",NAMES[d]));
    }
    ui.small("Each bank is shared across decks. Unset cues start at the beginning.");
}

fn row(
    ui: &mut Ui,
    app: &mut Studio,
    d: usize,
    playing: bool,
    pad: usize,
    slot: ScratchSlot,
    selection: Option<usize>,
) {
    let mut next = slot;
    let track = slot.row.and_then(|i| app.library.rows.get(i));
    let name = track.map_or("Empty".into(), |row| browser::scratch_title(row));
    let number = pad + 1;
    let title = ui.add_sized(
        [215., 28.],
        Label::new(format!("{number}  ·  {name}"))
            .truncate()
            .sense(Sense::hover()),
    );
    if let Some(index) = browser::scratch_drop(ui, &title) {
        next.row = Some(index);
    }
    if let Some(track) = track {
        title.on_hover_text(track.path.display().to_string());
    }
    let assign = ui
        .add_enabled(selection.is_some(), Button::new("Assign"))
        .on_hover_text(format!(
            "Assign the selected library track to slot {number}"
        ))
        .on_disabled_hover_text("Select a track in the current library view.");
    assign.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            assign.enabled(),
            format!("Assign to slot {number}"),
        )
    });
    if assign.clicked() {
        next.row = selection;
    }
    let combo = ComboBox::from_id_salt("start")
        .width(72.)
        .selected_text(cue_name(slot.cue))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut next.cue, None, "Start");
            for i in 0..8 {
                ui.selectable_value(&mut next.cue, Some(i), cue_name(Some(i)));
            }
        })
        .response;
    combo.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::ComboBox,
            combo.enabled(),
            format!("Slot {number} start · {}", cue_name(next.cue)),
        )
    });
    for (caption, value) in [
        ("Repeat", &mut next.repeat),
        ("Key lock", &mut next.key_lock),
    ] {
        let control = ui.checkbox(value, caption);
        control.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::Checkbox,
                control.enabled(),
                *value,
                format!("{caption} slot {number}"),
            )
        });
    }
    let assigned = slot.row.is_some();
    let load = ui
        .add_enabled(
            assigned && !playing && !app.held[d] && app.pending[d].is_none(),
            Button::new("Load"),
        )
        .on_hover_text("Shift-click to return to the previous track.")
        .on_disabled_hover_text(if assigned {
            "Pause, release Cue or wait for loading to finish."
        } else {
            "Assign a track first."
        });
    load.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            load.enabled(),
            format!("Load slot {number} on deck {}", NAMES[d]),
        )
    });
    let clear = ui
        .add_enabled(assigned, Button::new("Clear"))
        .on_hover_text("Remove this assignment. Keep the track in your library.");
    clear.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            clear.enabled(),
            format!("Clear slot {number}"),
        )
    });
    if clear.clicked() {
        next.row = None;
    }
    if next != slot {
        app.set_scratch_slot(pad, next);
    }
    if replacement_clicked(app, d, load) {
        app.trigger_scratch(d, pad, ui.input(|i| i.modifiers.shift));
    }
}

fn cue_name(cue: Option<usize>) -> String {
    cue.map_or_else(|| "Start".into(), |index| format!("Cue {}", index + 1))
}
