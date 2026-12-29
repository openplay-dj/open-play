use super::controls::*;
use crate::{
    studio::{Studio, title},
    wave,
};
use eframe::egui::*;
use std::path::PathBuf;

mod crates;

fn picker() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(
        "Music",
        &["mp3", "wav", "flac", "m4a", "aiff", "aif", "ogg"],
    )
}

enum Action {
    Load(usize, usize),
    Relink(usize),
    Toggle(usize),
}
fn row(ui: &mut Ui, rect: Rect, app: &Studio, i: usize, target: usize) -> Option<Action> {
    let t = &app.library.rows[i];
    let x = rect.left() + 14.;
    let y = rect.center().y;
    let color = app
        .loaded
        .iter()
        .position(|s| s.as_ref() == Some(&t.path))
        .map(|d| CHANNEL[d]);
    if rect.contains(ui.ctx().pointer_hover_pos().unwrap_or(Pos2::ZERO)) {
        ui.painter().rect_filled(rect, 0., CTRL);
    } else if i.is_multiple_of(2) {
        ui.painter().rect_filled(rect, 0., PANEL);
    }
    if let Some(c) = color {
        ui.painter()
            .rect_filled(r(rect.left(), rect.top(), 3., rect.height()), 0., c);
    }
    let preview = r(x, y - 12., 190., 24.);
    if t.overview.is_empty() {
        text(
            ui,
            preview.left_center(),
            Align2::LEFT_CENTER,
            if app.failed.contains(&i) {
                "Check file"
            } else if app.busy() {
                "Preparing…"
            } else {
                "Load for preview"
            },
            12.,
            SUB,
        );
    } else {
        wave::overview(ui.painter(), preview, &t.overview, None, None);
    }
    let end = rect.right();
    let info = r(x + 206., y - 14., end - x - 690., 28.);
    label(ui, info, &title(&t.path), 14., INK);
    ui.interact(info, ui.id().with(("file", i)), Sense::hover())
        .on_hover_text(t.path.display().to_string());
    let bpm = t
        .timing
        .fixed
        .or(t.bpm)
        .map_or_else(|| "—".into(), |b| format!("{b:.2}"));
    text(
        ui,
        pos2(end - 472., y),
        Align2::LEFT_CENTER,
        bpm,
        13.,
        if t.timing.fixed.is_some() { ON } else { INK },
    );
    let len = if t.seconds > 0. {
        time(t.seconds)
    } else {
        "—".into()
    };
    text(ui, pos2(end - 400., y), Align2::LEFT_CENTER, len, 13., SUB);
    if let Some(c) = app.library.crates().get(target) {
        let member = c.tracks.contains(&i);
        let action = if member { "Remove" } else { "Add" };
        if button(
            ui,
            r(end - 332., y - 12., 68., 24.),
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
    if button(
        ui,
        r(end - 256., y - 12., 62., 24.),
        ("link", i),
        "Relink",
        SUB,
        DARK,
    )
    .clicked()
    {
        return Some(Action::Relink(i));
    }
    for (d, &name) in NAMES.iter().enumerate().take(app.count) {
        let active = app.loaded[d].as_ref() == Some(&t.path);
        let x = end - 12. - 44. * (app.count - d) as f32;
        if button(
            ui,
            r(x, y - 12., 38., 24.),
            ("load", i, d),
            name,
            if active { DARK } else { CHANNEL[d] },
            if active { CHANNEL[d] } else { CTRL },
        )
        .on_hover_text(format!("Load deck {name}"))
        .clicked()
        {
            return Some(Action::Load(i, d));
        }
    }
    None
}

pub fn browser(ui: &mut Ui, app: &mut Studio, area: Rect) {
    let x = area.left() + 14.;
    let y = area.top();
    let end = area.right();
    ui.painter().rect_filled(area, 0., DARK);
    label(ui, r(x, y, 70., 46.), "Library", 17., INK);
    if button(
        ui,
        r(x + 202., y + 9., 90., 28.),
        "import",
        "+ Import",
        INK,
        BLUE,
    )
    .clicked()
        && let Some(files) = picker().pick_files()
    {
        app.import(files, false);
    }
    let browse = crates::toolbar(ui, app, r(x + 302., y + 9., end - x - 574., 28.));
    ui.put(
        r(end - 264., y + 10., 248., 26.),
        TextEdit::singleline(&mut app.search)
            .hint_text("Search tracks")
            .desired_width(232.),
    );
    let columns = r(area.left(), y + 46., area.width(), 24.);
    ui.painter().rect_filled(columns, 0., PANEL);
    for (left, s) in [
        (x, "PREVIEW"),
        (x + 206., "TRACK"),
        (end - 472., "BPM"),
        (end - 400., "LENGTH"),
        (
            end - 322.,
            if app.library.crates().is_empty() {
                ""
            } else {
                "CRATE"
            },
        ),
        (end - 96., "LOAD DECK"),
    ] {
        text(
            ui,
            pos2(left, columns.center().y),
            Align2::LEFT_CENTER,
            s,
            11.,
            SUB,
        );
    }
    let list = Rect::from_min_max(columns.left_bottom(), area.right_bottom());
    let mut rows = ui.new_child(UiBuilder::new().max_rect(list));
    rows.spacing_mut().item_spacing.y = 0.;
    let q = app.search.to_lowercase();
    let filtered = browse.filtered(&app.library, &q);
    let count = filtered.len();
    let status = if app.busy() {
        format!("Preparing  ·  {count}")
    } else if count == 1 {
        "1 track".into()
    } else {
        format!("{count} tracks")
    };
    label(ui, r(x + 72., y, 124., 46.), &status, 13., SUB);
    if filtered.is_empty() {
        let msg = if q.is_empty() && browse.open {
            "Choose All tracks, then Add to put a track in this crate."
        } else if q.is_empty() {
            "Drop music here or choose Import. Files stay in their original location."
        } else {
            "No matching tracks"
        };
        text(ui, list.center(), Align2::CENTER_CENTER, msg, 14., SUB);
    }
    let mut action = None;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(&mut rows, 34., filtered.len(), |ui, range| {
            for i in range {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
                if let Some(a) = row(ui, rect, app, filtered[i], browse.target) {
                    action = Some(a);
                }
            }
        });
    match action {
        Some(Action::Load(i, d)) => app.request(i, d),
        Some(Action::Toggle(i)) => match app.library.toggle_member(browse.target, i) {
            Ok(()) => app.mark_dirty(),
            Err(e) => app.message = e,
        },
        Some(Action::Relink(i)) => {
            if let Some(path) = picker().pick_file() {
                app.relink(i, path);
            }
        }
        None => {}
    }
}

pub fn dropped(ctx: &Context) -> Vec<PathBuf> {
    ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    })
}
