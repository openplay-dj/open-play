use super::*;

pub(super) fn bar_status(ui: &mut Ui, app: &mut Studio, bar: Rect, s: &Snapshot) {
    let x = bar.left();
    let c = bar.center();
    let w = bar.width();
    if let Some(error) = &app.save_error {
        label(
            ui,
            r(x + 14., bar.top(), w / 2. - 294., 36.),
            "Library changes unsaved",
            12.,
            GOLD,
        );
        if button(
            ui,
            r(c.x - 274., bar.top() + 5., 82., 26.),
            "retry",
            "Retry save",
            INK,
            CTRL,
        )
        .on_hover_text(error)
        .clicked()
        {
            app.save();
        }
    } else if app.message.is_empty() {
        text(
            ui,
            bar.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            "Double-click a fader or EQ to reset",
            12.,
            SUB,
        );
    } else {
        label(
            ui,
            r(x + 14., bar.top(), w / 2. - 214., 36.),
            &app.message,
            12.,
            GOLD,
        );
        if button(
            ui,
            r(c.x - 199., bar.top() + 6., 22., 24.),
            "dismiss",
            "×",
            SUB,
            CTRL,
        )
        .on_hover_text(&app.message)
        .clicked()
        {
            app.message.clear();
        }
    }
    let active = s.decks.iter().filter(|d| d.playing).count();
    text(
        ui,
        bar.right_center() - vec2(15., 0.),
        Align2::RIGHT_CENTER,
        format!("{active} playing"),
        12.,
        SUB,
    );
    let peak = app.audio.take_peak();
    let id = ui.id().with("master_level");
    let now = ui.input(|i| i.time);
    let (prior, until) = ui
        .data(|d| d.get_temp::<(f32, f64)>(id))
        .unwrap_or_default();
    // Paused scratching and the last block before EOF can both produce a peak
    // with no playing deck. Only the mixer knows whether the block was silent.
    let (peak, until) = if app.audio.failed() {
        (0., 0.)
    } else if now >= until || peak >= prior {
        (peak, now + 0.6)
    } else {
        (prior, until)
    };
    ui.data_mut(|d| d.insert_temp(id, (peak, until)));
    if active == 0 && peak > 0. {
        // Playback no longer drives redraws. Expire this reading once, then idle.
        ui.ctx().request_repaint_after_secs((until - now) as f32);
    }
    let level = if peak > 0. {
        format!("{:+.1} dBFS", 20. * peak.log10())
    } else {
        "−∞ dBFS".into()
    };
    let overload = peak > 1.;
    let area = r(bar.right() - 255., bar.top() + 5., 148., 26.);
    let readout = if overload {
        format!("CLIP   {level}")
    } else {
        format!("Master   {level}")
    };
    text(
        ui,
        area.right_center(),
        Align2::RIGHT_CENTER,
        &readout,
        12.,
        if overload { GOLD } else { SUB },
    );
    let meter = ui.interact(area, id, Sense::hover());
    meter.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &readout));
    meter.on_hover_text(
        "Peak before the output ceiling · lower Master or channel levels if CLIP appears",
    );
}
