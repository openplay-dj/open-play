use super::*;

pub(super) enum Action {
    Preview(usize),
    Claim(usize),
    Load(usize, usize),
    Relink(usize),
    Toggle(usize),
    AddToCrate(usize, usize),
    Open(usize, usize),
    List(setlist::Edit),
}
pub(super) fn selection_id() -> Id {
    Id::new("library track selection")
}

pub(super) fn show_window(ui: &mut Ui, row: &crate::library::Row) {
    match (row.tempo_window_seconds, row.key_window_seconds) {
        (None, None) => {}
        (Some(t), Some(k)) if t == k => {
            ui.colored_label(GOLD, format!("BPM and key estimated from the first {t} s"));
        }
        (tempo, key) => {
            for (name, limit) in [("BPM", tempo), ("Key", key)] {
                if let Some(s) = limit {
                    ui.colored_label(GOLD, format!("{name} estimated from the first {s} s"));
                }
            }
        }
    }
}

pub(super) fn row(
    ui: &mut Ui,
    rect: Rect,
    app: &Studio,
    rows: &table::Rows,
    browse: &crates::Browse,
    at: usize,
    header: &columns::Layout,
) -> Option<Action> {
    let i = rows.row(at);
    let slot = rows.slot(at);
    let t = &app.library.rows[i];
    let x = rect.left() + 14.;
    let y = rect.center().y;
    let color = app
        .loaded
        .iter()
        .position(|s| s.as_ref() == Some(&t.path))
        .map(|d| CHANNEL[d]);
    let layout = header.at_row(rect);
    let mut target = layout.title.shrink2(vec2(0., 1.));
    if app.library.hide_library_waves {
        target = target.with_min_x(x);
    }
    let ready = !t.overview.is_empty() && !app.failed.contains(&i);
    // Keep painting the title in its own column, but select through the
    // metadata cells. Retry and the trailing controls keep their own targets.
    let controls_x = rect.right() - 332.;
    let select = target.with_max_x(controls_x);
    let select = if ready { select.with_min_x(x) } else { select };
    let title = ui.interact(select, ui.id().with(("file", i)), Sense::click_and_drag());
    let name = table::track_name(t);
    let load = preview::double_click(&title, app, i);
    if title.clicked() || title.secondary_clicked() {
        title.request_focus();
        selection::click(ui, rows, browse, at, &app.search, title.secondary_clicked());
    }
    let selected = navigation::selected(ui, browse.list, i, slot) || selection::includes(ui, i);
    if title.has_focus() {
        navigation::title_focus(ui, title.id);
    }
    title.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, name.as_ref())
    });
    if selected {
        ui.painter()
            .rect_filled(rect, 0., BLUE.gamma_multiply(0.23));
        ui.painter().rect_filled(
            r(rect.left() + 6., rect.top() + 4., 3., rect.height() - 8.),
            0.,
            ON,
        );
    } else if title.has_focus() || rect.contains(ui.ctx().pointer_hover_pos().unwrap_or(Pos2::ZERO))
    {
        ui.painter().rect_filled(rect, 0., CTRL);
    } else if i.is_multiple_of(2) {
        ui.painter().rect_filled(rect, 0., PANEL);
    }
    if let Some(c) = color {
        ui.painter()
            .rect_filled(r(rect.left(), rect.top(), 3., rect.height()), 0., c);
    }
    let retry = !app.library.hide_library_waves
        && preview::cell(ui, app, i, r(x, y - 12., 190., 24.), &name);
    let end = rect.right();
    let mut info = target;
    if let Some(art) = &t.tags.cover
        && info.width() >= 105.
    {
        crate::view::artwork::paint(ui, art, r(info.left(), y - 13., 26., 26.));
        info = info.with_min_x(info.left() + 32.);
    }
    if let Some(setlist::List::History(session)) = browse.list {
        let play = &history_export::selected(&app.library, session)[slot];
        let stamp = history_export::local_time(play.at_ms);
        let source = if play.manual { " · Inserted" } else { "" };
        label(ui, info.with_max_y(y + 1.), &name, 14., INK);
        label(
            ui,
            info.with_min_y(y + 1.),
            &format!(
                "{} · {stamp}{source} · {}",
                NAMES[play.deck],
                t.tags.artist()
            ),
            12.,
            SUB,
        );
    } else if t.tags.artist().is_empty() || layout.shows(crate::library::Column::Artist) {
        label(ui, info, &name, 14., INK);
    } else {
        label(ui, info.with_max_y(y + 1.), &name, 14., INK);
        label(ui, info.with_min_y(y + 1.), t.tags.artist(), 12., SUB);
    }
    drag::start(ui, &title, rows, i);
    let picked = crates::containing::menu(&title, app, i, browse.list)
        .or(load)
        .or(retry.then_some(Action::Preview(i)));
    title.on_hover_ui(|ui| {
        if let Some(art) = &t.tags.cover {
            let (rect, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
            crate::view::artwork::paint(ui, art, rect);
        }
        ui.label(name.as_ref());
        show_window(ui, t);
        ui.label(format!("Plays · {}", t.plays));
        if let Some(stars) = t.tags.rating {
            ui.label(format!("Rating · {stars}/5"));
        }
        for field in [t.tags.artist(), t.tags.album()] {
            if !field.is_empty() {
                ui.label(field);
            }
        }
        if !t.tags.comment.is_empty() {
            ui.label(format!("Comment · {}", t.tags.comment));
        }
        ui.weak(t.path.display().to_string());
        ui.label("Click to select. ↑/↓ moves through matching tracks.");
        if !matches!(browse.list, Some(setlist::List::History(_))) {
            ui.label("Shift-click a range. Cmd/Ctrl-click to toggle tracks.");
            ui.label("Drag the selection to Prepare or a crate. Decks load one track.");
        }
        if let Some(deck) = app.active_deck {
            ui.label(format!("Double-click to load paused deck {}.", NAMES[deck]));
        }
        ui.label("Shift+←/→ loads A/B. Cmd/Ctrl+P adds to Prepare.");
        ui.label("Drag onto a paused deck. Right-click for details, Prepare, History and crates.");
    });
    for (column, rect) in layout.cells() {
        column.paint(ui, rect, t);
    }
    if let Some(list) = browse.list {
        if let Some(edit) = setlist::remove(ui, r(controls_x, y - 12., 68., 24.), list, i, slot) {
            return Some(Action::List(edit));
        }
    } else if let Some(c) = app.library.crates().get(browse.target) {
        let member = c.contains_track(i, &app.library.rows[i]);
        if c.smart.is_some() {
            let rect = r(controls_x, y - 12., 68., 24.);
            let status = if member { "In crate" } else { "Outside" };
            text(
                ui,
                rect.center(),
                Align2::CENTER_CENTER,
                status,
                11.,
                if member { ON } else { SUB },
            );
            ui.interact(rect, ui.id().with(("smart status", i)), Sense::hover())
                .on_hover_text(format!("{} · Change membership with Rules", c.name));
        } else {
            let action = if member { "Remove" } else { "Add" };
            if button(
                ui,
                r(controls_x, y - 12., 68., 24.),
                ("membership", i),
                action,
                if member { SUB } else { ON },
                CTRL,
            )
            .on_hover_text(if member {
                format!("Remove from {} only", c.name)
            } else {
                format!("Add to {}", c.name)
            })
            .clicked()
            {
                return Some(Action::Toggle(i));
            }
        }
    }
    if button(
        ui,
        r(end - 256., y - 12., 62., 24.),
        ("link", i),
        "Relink",
        if app.failed.contains(&i) { GOLD } else { SUB },
        DARK,
    )
    .on_hover_text(if app.failed.contains(&i) {
        "Could not load this track. Reconnect the drive or locate the original audio."
    } else if t.alternate.is_some() {
        "Fallback enabled for missing audio. Manage it under Files and playlists → Find duplicate names → Same audio."
    } else {
        "Locate a moved original while keeping its cues and grid."
    })
    .clicked()
    {
        return Some(Action::Relink(i));
    }
    for (d, &name) in NAMES.iter().enumerate().take(app.count) {
        let active = app.loaded[d].as_ref() == Some(&t.path);
        let x = end - 12. - 44. * (app.count - d) as f32;
        let load = button(
            ui,
            r(x, y - 12., 38., 24.),
            ("load", i, d),
            name,
            if active { DARK } else { CHANNEL[d] },
            if active { CHANNEL[d] } else { CTRL },
        )
        .on_hover_text(format!("Load deck {name}"));
        if load.clicked() {
            return Some(Action::Load(i, d));
        }
        // The successor can finish decoding between press and release.
        // Reserve only this deck now. A drag off the button still cancels Load.
        if load.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_down()) {
            return Some(Action::Claim(d));
        }
    }
    picked
}
