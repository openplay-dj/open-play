mod master;
use super::*;

fn zoom(app: &mut Studio, inward: bool) {
    let factor = if inward { 0.5 } else { 2. };
    app.zoom = (app.zoom * factor).clamp(1., 16.);
}

pub(super) fn zoom_keys(ctx: &Context, app: &mut Studio, was_blocked: bool) {
    if was_blocked || transport::blocked(ctx, app) {
        return;
    }
    let before = app.zoom;
    ctx.input(|input| {
        let allowed = |mods: Modifiers| mods.is_none() || mods == Modifiers::SHIFT;
        if !input.focused
            || !allowed(input.modifiers)
            || input.pointer.any_down()
            || input.pointer.any_released()
            || input.key_pressed(Key::Escape)
            || input
                .events
                .iter()
                .any(|e| matches!(e, Event::Ime(_) | Event::WindowFocused(false)))
        {
            return;
        }
        for event in &input.events {
            if let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
                && allowed(*modifiers)
            {
                match key {
                    Key::Plus | Key::Equals => zoom(app, true),
                    Key::Minus => zoom(app, false),
                    _ => {}
                }
            }
        }
    });
    if app.zoom != before {
        ctx.request_repaint();
    }
}

pub(super) fn header(ui: &mut Ui, app: &mut Studio, rect: Rect, s: &Snapshot) {
    let (x, y, end) = (rect.left() + 16., rect.top(), rect.right());
    let compact = rect.width() < 1080.;
    let mode_width = if compact { 57. } else { 61. };
    let mode_x = x + if compact { 84. } else { 126. };
    let zoom_x = x + if compact { 239. } else { 294. };
    let phase_x = zoom_x + 101.;
    let master_x = end - if compact { 276. } else { 303. };
    ui.painter().rect_filled(rect, 0., PANEL);
    if !compact {
        for (i, h) in [8., 15., 21., 13., 6.].into_iter().enumerate() {
            ui.painter()
                .rect_filled(r(x + i as f32 * 4., y + 22. - h / 2., 2.5, h), 1., ON);
        }
    }
    text(
        ui,
        pos2(x + if compact { 0. } else { 28. }, y + 21.),
        Align2::LEFT_CENTER,
        "openplay",
        if compact { 17. } else { 19. },
        INK,
    );
    for (i, n) in [2, 4].into_iter().enumerate() {
        let active = app.count == n;
        let mode = button(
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
        );
        if n == 2
            && !active
            && mode.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_down())
            && !s.decks[2..].iter().any(|d| d.playing)
        {
            for d in 2..4 {
                app.claim_before_autoplay(d);
            }
        }
        if mode.clicked() {
            app.set_count(n);
        }
    }
    direction(
        ui,
        app,
        Rect::from_center_size(
            pos2(zoom_x - if compact { 18. } else { 22. }, y + 22.),
            vec2(30., 28.),
        ),
    );
    if button(ui, r(zoom_x, y + 8., 27., 28.), "out", "−", INK, CTRL)
        .on_hover_text("Zoom waveforms out (− or _)")
        .clicked()
    {
        zoom(app, false);
    }
    text(
        ui,
        pos2(zoom_x + 48., y + 22.),
        Align2::CENTER_CENTER,
        format!("{}s", app.zoom),
        13.,
        SUB,
    );
    if button(ui, r(zoom_x + 68., y + 8., 27., 28.), "in", "+", INK, CTRL)
        .on_hover_text("Zoom waveforms in (+ or =)")
        .clicked()
    {
        zoom(app, true);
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
    master::controls(ui, app, s, r(master_x, y + 8., end - master_x - 128., 28.));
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

fn direction(ui: &mut Ui, app: &mut Studio, area: Rect) {
    let vertical = app.library.vertical_waves;
    let response = ui.interact(area, ui.id().with("wave direction"), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Button,
            response.enabled(),
            vertical,
            "Vertical waveforms",
        )
    });
    let p = ui.painter();
    p.rect_filled(
        area,
        3.,
        if vertical {
            BLUE
        } else if response.hovered() {
            HOVER
        } else {
            CTRL
        },
    );
    if response.has_focus() {
        p.rect_stroke(area, 3., (1.5, INK), StrokeKind::Inside);
    }
    let center = area.center();
    let point = |time: f32, cross: f32| {
        center
            + if vertical {
                vec2(cross, time)
            } else {
                vec2(time, cross)
            }
    };
    for offset in [-5., 5.] {
        for (i, h) in [1., 2., 3.5, 1.5, 2.5, 1., 3., 1., 2.]
            .into_iter()
            .enumerate()
        {
            let t = (i as f32 - 4.) * 2.;
            p.line_segment([point(t, offset - h), point(t, offset + h)], (1.25, INK));
        }
    }
    if response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if vertical {
            "Vertical waveforms · Switch to horizontal"
        } else {
            "Horizontal waveforms · Switch to vertical"
        })
        .clicked()
    {
        app.library.vertical_waves = !vertical;
        app.mark_settings_dirty();
    }
}
