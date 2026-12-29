use super::controls::*;
use crate::{
    studio::{Studio, title},
    wave,
};
use eframe::egui::*;

mod backup;
mod crates;
pub(super) mod drag;
mod table;
const ROW_HEIGHT: f32 = 34.;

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
    Open(usize, usize),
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
            } else if app.preparation_paused {
                "Load for preview"
            } else if app.busy() {
                "Preparing…"
            } else {
                "Load for preview"
            },
            12.,
            SUB,
        );
    } else {
        wave::preview(ui.painter(), preview, &t.overview);
    }
    let end = rect.right();
    let info = r(x + 206., y - 16., end - x - 744., 32.);
    let name = table::track_name(t);
    if t.tags.artist.is_empty() {
        label(ui, info, &name, 14., INK);
    } else {
        label(ui, info.with_max_y(y + 1.), &name, 14., INK);
        label(ui, info.with_min_y(y + 1.), &t.tags.artist, 12., SUB);
    }
    let title = ui.interact(info, ui.id().with(("file", i)), Sense::click_and_drag());
    drag::start(&title, i);
    let picked = crates::containing::menu(&title, app, i);
    title.on_hover_ui(|ui| {
        ui.label(name.as_ref());
        for field in [&t.tags.artist, &t.tags.album] {
            if !field.is_empty() {
                ui.label(field);
            }
        }
        ui.weak(t.path.display().to_string());
        ui.label("Drag onto a paused deck. Right-click to show containing crates.");
    });
    let bpm = t
        .timing
        .fixed
        .or(t.bpm)
        .map_or_else(|| "—".into(), |b| format!("{b:.2}"));
    text(
        ui,
        pos2(end - 526., y),
        Align2::LEFT_CENTER,
        bpm,
        13.,
        if t.timing.fixed.is_some() { ON } else { INK },
    );
    label(
        ui,
        r(end - 458., y - 12., 52., 24.),
        t.key.as_deref().unwrap_or("—"),
        13.,
        if t.key.is_some() { INK } else { SUB },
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
        if app.failed.contains(&i) { GOLD } else { SUB },
        DARK,
    )
    .on_hover_text(if app.failed.contains(&i) {
        "Could not load this track. Reconnect the drive or locate the original audio."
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
    picked.map(|target| Action::Open(target, i))
}

pub fn browser(ui: &mut Ui, app: &mut Studio, area: Rect) {
    let x = area.left() + 14.;
    let y = area.top();
    let end = area.right();
    ui.painter().rect_filled(area, 0., DARK);
    let modal = backup::menu(ui, app, r(x, y + 9., 64., 28.));
    let queue_width = (area.width() - 970.).clamp(0., 34.) + 96.;
    let import = x + 72. + queue_width;
    if button(
        ui,
        r(import, y + 9., 64., 28.),
        "import",
        "+ Import",
        INK,
        BLUE,
    )
    .on_hover_text("Import music files")
    .clicked()
        && let Some(files) = picker().pick_files()
    {
        app.import(files, false);
    }
    if button(
        ui,
        r(import + 68., y + 9., 58., 28.),
        "import folder",
        "Folder",
        ON,
        CTRL,
    )
    .on_hover_text("Create a crate from a folder and its subfolders")
    .clicked()
        && let Some(path) = picker().pick_folder()
    {
        app.import_folder(path);
    }
    let toolbar = import + 134.;
    let browse = crates::toolbar(ui, app, r(toolbar, y + 9., end - toolbar - 272., 28.));
    if !modal {
        crates::dropped(ui, app, area, &browse);
    }
    table::search(ui, &mut app.search, end, y);
    let columns = r(area.left(), y + 46., area.width(), 24.);
    let filtered = table::header(ui, columns, app, browse.open.then_some(browse.target));
    let list = Rect::from_min_max(columns.left_bottom(), area.right_bottom());
    let mut rows = ui.new_child(UiBuilder::new().max_rect(list));
    rows.spacing_mut().item_spacing.y = 0.;
    let q = app.search.trim();
    let count = filtered.len();
    if app.queued() > 0 {
        let caption = if app.preparation_paused {
            "Resume"
        } else if queue_width < 124. {
            "Pause"
        } else {
            "Pause queue"
        };
        let tooltip = format!(
            "{count} tracks shown. Pause or resume background previews after the current file. Deck loads continue."
        );
        if button(
            ui,
            r(x + 66., y + 9., queue_width, 28.),
            "preparation",
            &format!("{caption} · {}", app.queued()),
            ON,
            CTRL,
        )
        .on_hover_text(tooltip)
        .clicked()
        {
            app.preparation_paused = !app.preparation_paused;
            ui.ctx().request_repaint();
        }
    } else {
        let status = if app.busy() {
            format!("Preparing · {count}")
        } else if count == 1 {
            "1 track".into()
        } else {
            format!("{count} tracks")
        };
        label(ui, r(x + 66., y, queue_width, 46.), &status, 13., SUB);
    }
    if filtered.is_empty() {
        let msg = if q.is_empty() && browse.open {
            "Choose All tracks, then Add to put a track in this crate."
        } else if q.is_empty() {
            "Drop files or folders here, or choose Import or Folder. Files stay in place."
        } else {
            "No matching tracks"
        };
        text(ui, list.center(), Align2::CENTER_CENTER, msg, 14., SUB);
    }
    let mut action = None;
    crates::containing::list(&filtered, browse.reveal, list.height()).show_rows(
        &mut rows,
        ROW_HEIGHT,
        filtered.len(),
        |ui, range| {
            for i in range {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
                if let Some(a) = row(ui, rect, app, filtered.row(i), browse.target) {
                    action = Some(a);
                }
            }
        },
    );
    match action {
        Some(Action::Open(target, i)) => crates::containing::open(ui, target, i),
        Some(Action::Load(i, d)) => app.load_from_library(i, d),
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
