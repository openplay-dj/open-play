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
    } else if !app.message.is_empty() {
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
    } else if let Some(row) = app.dropped_track() {
        drop_choice(ui, app, bar, row, s);
    } else {
        text(
            ui,
            bar.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            "Double-click a fader or EQ to reset",
            12.,
            SUB,
        );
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
    let id = ui.id().with("master_level");
    let now = ui.input(|i| i.time);
    let mut held = ui
        .data(|d| d.get_temp::<[(f32, f64); 3]>(id))
        .unwrap_or_default();
    // Scratch and the final block at EOF can peak even with no playing deck.
    // Hold each maximum separately so release never prolongs a CLIP warning.
    if app.audio.failed() {
        held = Default::default();
    } else {
        for ((value, until), sample) in held.iter_mut().zip(s.meter) {
            if now >= *until || sample >= *value {
                *value = sample;
                *until = now + 0.6;
            }
            if active == 0 && *value > 0. {
                ui.ctx().request_repaint_after_secs((*until - now) as f32);
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(id, held));
    let [peak, output, reduction] = held.map(|(v, _)| v);
    let overload = peak > 1.;
    let limiting = reduction >= 0.05;
    let area = r(bar.right() - 255., bar.top() + 2., 148., 32.);
    let title = if overload { "CLIP" } else { "Master" };
    let level = dbfs(peak);
    text(
        ui,
        area.right_center() - vec2(0., if limiting { 8. } else { 0. }),
        Align2::RIGHT_CENTER,
        format!("{title}   {level}"),
        12.,
        if overload { GOLD } else { SUB },
    );
    if limiting {
        text(
            ui,
            area.right_center() + vec2(0., 8.),
            Align2::RIGHT_CENTER,
            format!("LIMIT   {reduction:.1} dB"),
            12.,
            GOLD,
        );
    }
    let meter = ui.interact(area, id, Sense::hover());
    let warning = if overload { "CLIP · " } else { "" };
    let details = format!(
        "{warning}Master peak before headroom {level}\nOutput peak {}\nLimiter reduction {reduction:.1} dB",
        dbfs(output),
    );
    meter.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &details));
    meter.on_hover_text(format!(
        "{details}\nLower Master or channel levels if CLIP appears."
    ));
}

fn dbfs(peak: f32) -> String {
    if peak > 0. {
        format!("{:+.1} dBFS", 20. * peak.log10())
    } else {
        "−∞ dBFS".into()
    }
}

fn drop_choice(ui: &mut Ui, app: &mut Studio, bar: Rect, row: usize, snapshot: &Snapshot) {
    let Some(track) = app.library.rows.get(row) else {
        return;
    };
    let title = browser::scratch_title(track);
    let dismiss_x = bar.center().x - 177. - 60.;
    let start = dismiss_x - 38. * app.count as f32;
    let left = bar.left() + 14.;
    let caption = r(left, bar.top(), (start - left - 5.).max(0.), bar.height());
    label(ui, caption, &format!("Load {title}"), 12., INK);
    ui.interact(caption, ui.id().with(("dropped song", row)), Sense::hover())
        .on_hover_text(format!("{title}\n{}", track.path.display()));

    for (d, name) in NAMES.iter().take(app.count).enumerate() {
        let bounds = r(start + d as f32 * 38., bar.top() + 5., 34., 26.);
        let available = snapshot.decks[d].can_drop;
        let mut cell = ui.new_child(
            UiBuilder::new()
                .id_salt(("dropped song", row, d))
                .max_rect(bounds),
        );
        if !available {
            cell.disable();
        }
        let choice = cell.interact(bounds, cell.id().with("load"), Sense::click());
        let action = format!("Load {title} on deck {name}");
        choice.widget_info(|| WidgetInfo::labeled(WidgetType::Button, choice.enabled(), &action));
        let bg = if choice.hovered() || choice.has_focus() {
            HOVER
        } else {
            CTRL
        };
        cell.painter().rect_filled(bounds, 3., bg);
        text(
            &cell,
            bounds.center(),
            Align2::CENTER_CENTER,
            format!("→ {name}"),
            13.,
            if available { CHANNEL[d] } else { SUB },
        );
        if choice
            .on_disabled_hover_text(format!("Deck {name} is unavailable. Choose a paused deck."))
            .on_hover_text(action)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            app.choose_dropped_track(Some(d));
            return;
        }
    }
    if button(
        ui,
        r(dismiss_x, bar.top() + 5., 60., 26.),
        ("dismiss dropped song", row),
        "Dismiss",
        SUB,
        CTRL,
    )
    .on_hover_text("Keep the song in the library without loading a deck")
    .clicked()
    {
        app.choose_dropped_track(None);
    }
}
