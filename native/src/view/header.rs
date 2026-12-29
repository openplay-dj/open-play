use super::*;
pub(super) fn header(ui: &mut Ui, app: &mut Studio, rect: Rect, s: &Snapshot) {
    let (x, y, end) = (rect.left() + 16., rect.top(), rect.right());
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
            r(x + 126. + 70. * i as f32, y + 8., 67., 28.),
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
    if button(ui, r(x + 282., y + 8., 27., 28.), "out", "−", INK, CTRL).clicked() {
        app.zoom = (app.zoom * 2.).min(16.);
    }
    text(
        ui,
        pos2(x + 330., y + 22.),
        Align2::CENTER_CENTER,
        format!("{}s", app.zoom),
        13.,
        SUB,
    );
    if button(ui, r(x + 350., y + 8., 27., 28.), "in", "+", INK, CTRL).clicked() {
        app.zoom = (app.zoom / 2.).max(1.);
    }
    if app.loaded.iter().all(Option::is_none)
        && !app.busy()
        && app.has_session()
        && button(
            ui,
            r(x + 393., y + 8., 124., 28.),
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
            r(x + 393., y + 8., 92., 28.),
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
        quantize::global(ui, app, s, r(x + 490., y + 8., 30., 28.));
    }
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
        pos2(end - 337., y + 22.),
        Align2::RIGHT_CENTER,
        state,
        13.,
        if app.audio.failed() { GOLD } else { ON },
    );
    text(
        ui,
        pos2(end - 303., y + 22.),
        Align2::LEFT_CENTER,
        "Master",
        13.,
        SUB,
    );
    let mut master = s.master;
    if fader(
        ui,
        r(end - 250., y + 8., 122., 28.),
        "Master",
        &mut master,
        0.7,
        ON,
    ) {
        app.audio.edit(|e| e.master = master);
    }
    if button(
        ui,
        r(end - 104., y + 8., 90., 28.),
        "pause",
        "Pause all",
        INK,
        CTRL,
    )
    .clicked()
    {
        app.stop_all();
    }
}
