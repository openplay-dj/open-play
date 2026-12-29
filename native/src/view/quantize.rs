use super::*;
use crate::engine::Division;

pub(super) fn global(ui: &mut Ui, app: &mut Studio, s: &Snapshot, rect: Rect) {
    let enabled = s.decks[..app.count].iter().filter(|d| d.quantize).count();
    let all = enabled == app.count;
    let mixed = enabled > 0 && !all;
    let caption = if mixed { "Q·" } else { "Q" };
    let response = button(
        ui,
        rect,
        "quantize",
        caption,
        if mixed { GOLD } else { INK },
        if all { BLUE } else { CTRL },
    );
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Checkbox,
            true,
            all,
            format!("Quantize enabled on {enabled} of {} decks", app.count),
        )
    });
    if response
        .on_hover_text(
            "Toggle Quantize for all decks · click a deck letter for individual settings",
        )
        .clicked()
    {
        app.audio.edit(|e| {
            for deck in &mut e.decks {
                deck.quantize = !all;
            }
        });
    }
}

pub(super) fn deck(ui: &mut Ui, app: &mut Studio, s: &Snapshot, d: usize) {
    ui.horizontal(|ui| {
        let mut q = s.decks[d].quantize;
        if ui
            .checkbox(&mut q, format!("Quantize {}", NAMES[d]))
            .on_hover_text("Snap new cues and loops to the grid. Saved timestamps stay exact.")
            .changed()
        {
            app.audio.edit(|e| e.decks[d].quantize = q);
        }
        let mut value = app.library.division;
        ui.label("All decks");
        ComboBox::from_id_salt("division")
            .selected_text(value.label())
            .show_ui(ui, |ui| {
                for option in Division::ALL {
                    ui.selectable_value(&mut value, option, option.label());
                }
            });
        if value != app.library.division {
            app.audio.edit(|e| {
                for deck in &mut e.decks {
                    deck.division = value;
                }
            });
            app.library.division = value;
            app.mark_settings_dirty();
        }
    });
}
