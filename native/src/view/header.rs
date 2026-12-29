use super::*;
pub(super) fn header(ui: &mut Ui, app: &mut Studio, rect: Rect, s: &Snapshot) {
    let (x, y, end) = (rect.left() + 16., rect.top(), rect.right());
    let compact = rect.width() < 1080.;
    let mode_width = if compact { 57. } else { 67. };
    let mode_x = x + if compact { 113. } else { 126. };
    let zoom_x = x + if compact { 239. } else { 282. };
    let phase_x = zoom_x + if compact { 101. } else { 111. };
    let master_x = end - if compact { 276. } else { 303. };
    ui.painter().rect_filled(rect, 0., PANEL);
    for (i, h) in [8., 15., 21., 13., 6.].into_iter().enumerate() {
        ui.painter()
            .rect_filled(r(x + i as f32 * 4., y + 22. - h / 2., 2.5, h), 1., ON);
    }
    text(
        ui,
        pos2(x + 28., y + 21.),
        Align2::LEFT_CENTER,
        "openplay",
        19.,
        INK,
    );
    for (i, n) in [2, 4].into_iter().enumerate() {
        let active = app.count == n;
        if button(
            ui,
            r(
                mode_x + (mode_width + 3.) * i as f32,
                y + 8.,
                mode_width,
                28.,
            ),
            ("mode", n),
            if n == 2 { "2 decks" } else { "4 decks" },
            INK,
            if active { BLUE } else { CTRL },
        )
        .clicked()
        {
            app.set_count(n);
        }
    }
    if button(ui, r(zoom_x, y + 8., 27., 28.), "out", "−", INK, CTRL).clicked() {
        app.zoom = (app.zoom * 2.).min(16.);
    }
    text(
        ui,
        pos2(zoom_x + 48., y + 22.),
        Align2::CENTER_CENTER,
        format!("{}s", app.zoom),
        13.,
        SUB,
    );
    if button(ui, r(zoom_x + 68., y + 8., 27., 28.), "in", "+", INK, CTRL).clicked() {
        app.zoom = (app.zoom / 2.).max(1.);
    }
    if app.loaded.iter().all(Option::is_none)
        && !app.busy()
        && app.has_session()
        && button(
            ui,
            r(phase_x, y + 8., 124., 28.),
            "restore",
            "Restore decks",
            ON,
            CTRL,
        )
        .on_hover_text("Load the last session paused")
        .clicked()
    {
        app.restore_session();
    }
    if app.loaded.iter().any(Option::is_some)
        && button(
            ui,
            r(phase_x, y + 8., 92., 28.),
            "phase",
            "Grid phase",
            INK,
            if app.phase { BLUE } else { CTRL },
        )
        .on_hover_text("Show beat offset and tempo differences against Master")
        .clicked()
    {
        app.phase = !app.phase;
    }
    if app.loaded.iter().any(Option::is_some) {
        quantize::global(ui, app, s, r(phase_x + 97., y + 8., 30., 28.));
    }
    record::controls(ui, app, s, r(phase_x + 134., y + 8., 90., 28.));
    let state = if app.audio.failed() {
        "Output lost"
    } else if !app.audible {
        "Muted preview"
    } else if app.audio.underruns() > 0 {
        "Output gaps"
    } else {
        "Audio on"
    };
    text(
        ui,
        pos2(master_x - if compact { 12. } else { 34. }, y + 22.),
        Align2::RIGHT_CENTER,
        state,
        13.,
        if app.audio.failed() { GOLD } else { ON },
    );
    text(
        ui,
        pos2(master_x, y + 22.),
        Align2::LEFT_CENTER,
        "Master",
        13.,
        SUB,
    );
    let mut master = s.master;
    if fader(
        ui,
        r(master_x + 53., y + 8., end - master_x - 181., 28.),
        "Master",
        &mut master,
        0.7,
        ON,
    ) {
        app.audio.edit(|e| e.master = master);
    }
    let pause = button(
        ui,
        r(end - 104., y + 8., 90., 28.),
        "pause",
        "Pause all",
        INK,
        CTRL,
    );
    // Claim queued successors before this frame's load tick. A release must
    // not pause a deck restarted while the button was held.
    let pointer_click = pause.clicked_by(PointerButton::Primary);
    let pressed = (pause.is_pointer_button_down_on() || pointer_click)
        && ui.input(|i| i.pointer.primary_pressed());
    if pressed || (pause.clicked() && !pointer_click) {
        app.stop_all();
    }
}
