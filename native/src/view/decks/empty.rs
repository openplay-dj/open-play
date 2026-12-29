use super::*;

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, area: Rect) {
    if app.pending[d].is_some() {
        let cancel = button(
            ui,
            Rect::from_center_size(area.center(), vec2(126., 32.)),
            ("cancel load", d, app.deck_epoch[d]),
            &format!("Cancel load {}", NAMES[d]),
            INK,
            CTRL,
        );
        if cancel.clicked() || primary_down(&cancel) {
            app.pending[d] = None;
        }
        return;
    }
    if let Some(row) = app.missing_assignment(d) {
        let rect = Rect::from_center_size(area.center(), vec2(112., 32.));
        if button(
            ui,
            rect,
            ("retry", d, row),
            &format!("Retry {}", NAMES[d]),
            GOLD,
            CTRL,
        )
        .on_hover_text(
            "Reconnect the drive or Relink in the library, then restore this deck paused.",
        )
        .clicked()
        {
            app.retry_restore(d);
        }
        return;
    }
    let banks = button(
        ui,
        r(area.right() - 124., area.top() + 2., 116., 26.),
        ("scratch banks", d, app.deck_epoch[d]),
        "Scratch Banks",
        ON,
        CTRL,
    );
    banks.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            banks.enabled(),
            format!("Scratch Banks for deck {}", NAMES[d]),
        )
    });
    if banks
        .on_hover_text("Assign a library track or load a saved slot here.")
        .clicked()
    {
        app.active_deck = Some(d);
        app.pads = Some(d);
        app.show_banks = true;
    }
    let previous = app.can_previous(d);
    let double = app.double_source(d).is_some();
    if previous || double {
        let width = if previous && double { 180. } else { 86. };
        let rect = Rect::from_center_size(area.center() + vec2(0., 23.), vec2(width, 28.));
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.horizontal(|ui| {
                if previous {
                    super::super::performance::previous_button(ui, app, d, false);
                }
                if double {
                    super::super::performance::double_button(ui, app, d);
                }
            });
        });
    }
    text(
        ui,
        area.center() - vec2(0., 10.),
        Align2::CENTER_CENTER,
        format!("Load {} from the library", NAMES[d]),
        14.,
        SUB,
    );
}
