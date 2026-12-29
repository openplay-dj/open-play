use super::*;

// Keep the name and selection background legible even for black or white tags.
pub(super) fn tag(ui: &Ui, row: &Response, rgb: Option<[u8; 3]>) {
    if let Some([r, g, b]) = rgb {
        let bar = row.rect.shrink2(vec2(1., 3.));
        let color = Color32::from_rgb(r, g, b);
        ui.painter()
            .rect_filled(bar.with_max_x(bar.left() + 3.), 1., color);
    }
}

fn rgb(color: Color32) -> [u8; 3] {
    [color.r(), color.g(), color.b()]
}

// A second egui popup would replace the crate menu. Show the picker in
// the same popup and commit only on Apply.
pub(super) fn picker(ui: &mut Ui, id: Id, picked: &mut Option<chooser::Choice>) -> bool {
    let Some(mut color) = ui.data(|d| d.get_temp::<Color32>(id)) else {
        return false;
    };
    ui.spacing_mut().slider_width = 220.;
    ui.strong("Crate color");
    if color_picker::color_picker_color32(ui, &mut color, color_picker::Alpha::Opaque) {
        ui.data_mut(|d| d.insert_temp(id, color));
    }
    ui.horizontal(|ui| {
        if ui.button("Apply color").clicked() {
            *picked = Some(chooser::Choice::Settings(chooser::Setting::Color(Some(
                rgb(color),
            ))));
            ui.close();
        }
        if ui.button("Cancel").clicked() {
            ui.close();
        }
    });
    true
}

pub(super) fn edit(ui: &mut Ui, current: Option<[u8; 3]>, id: Id) -> Option<chooser::Choice> {
    let mut next = current;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.label("Color");
        if ui.button("Custom…").clicked() {
            let [r, g, b] = current.unwrap_or(rgb(GOLD));
            ui.data_mut(|d| d.insert_temp(id, Color32::from_rgb(r, g, b)));
        }
        for (name, color) in NAMES.into_iter().zip(CHANNEL) {
            if ui
                .add(Button::new(RichText::new(name).color(color)).fill(CTRL))
                .on_hover_text(format!("Use deck {name} color"))
                .clicked()
            {
                next = Some(rgb(color));
                ui.close();
            }
        }
        if ui
            .add_enabled(current.is_some(), Button::new("Clear"))
            .on_hover_text("Remove color tag")
            .clicked()
        {
            next = None;
            ui.close();
        }
    });
    (next != current).then_some(chooser::Choice::Settings(chooser::Setting::Color(next)))
}
