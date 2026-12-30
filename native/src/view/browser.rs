use super::controls::*;
use crate::{
    studio::{Studio, title},
    wave,
};
use eframe::egui::*;

mod analysis;
mod autoplay;
mod backup;
mod columns;
mod controller;
mod crates;
mod details;
pub(super) mod drag;
mod history_export;
mod navigation;
pub(crate) mod picker;
mod preview;
mod row;
mod selection;
mod setlist;
mod table;
use row::{Action, row};
const ROW_HEIGHT: f32 = 34.;

pub(super) fn scratch_title(track: &crate::library::Row) -> std::borrow::Cow<'_, str> {
    table::track_name(track)
}

pub(super) fn scratch_drop(ui: &Ui, target: &Response) -> Option<usize> {
    drag::track_target(ui, target)
}

pub(super) fn scratch_selection(ui: &Ui) -> Option<usize> {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data(|d| d.get_temp::<(u64, Option<usize>)>(row::selection_id().with("scratch")))
        .filter(|(at, _)| *at == pass)
        .and_then(|(_, row)| row)
}

pub(super) fn draw(
    ui: &mut Ui,
    app: &mut Studio,
    area: Rect,
    drop_deck: Option<usize>,
    end_seen: bool,
) {
    picker::poll(app, ui.ctx());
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
    {
        picker::files(app, ui.ctx());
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
    {
        picker::folder(app, ui.ctx());
    }
    let toolbar = import + 134.;
    let mut browse = crates::toolbar(ui, app, r(toolbar, y + 9., end - toolbar - 272., 28.));
    navigation::restore(ui, app.library.selected_row, &mut browse);
    let editing = modal.is_some() || browse.editing_smart || details::dialog(ui, app);
    if !editing {
        drag::files(ui, app, area, &browse, drop_deck);
    }
    let search = search(ui, &mut app.search, end, y);
    let columns = r(area.left(), y + 46., area.width(), 24.);
    ui.painter().rect_filled(columns, 0., PANEL);
    let layout = columns::Layout::choose(ui, columns, &app.library.columns);
    let clearing_prepare = setlist::tabs(ui, columns, app, &mut browse, layout.tabs);
    controller::dispatch(ui, app, &mut browse, editing || search.has_focus());
    let filtered = table::header(ui, columns, app, &mut browse, &layout);
    let selected_count = selection::reconcile(ui, &browse, &app.search, &filtered);
    if search.changed() {
        navigation::follow_selection(ui, &mut browse);
    }
    if let Some(backup::Dialog::Analysis(opener)) = modal {
        analysis::dialog(ui, app, opener, &filtered);
    }
    autoplay::control(
        ui,
        app,
        columns,
        browse.list,
        &filtered,
        end_seen,
        clearing_prepare || matches!(modal, Some(backup::Dialog::Backup)),
    );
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
        let status = if let Some(status) = app.backup_status() {
            status.into()
        } else if app.busy() {
            format!("Preparing · {count}")
        } else if selected_count > 1 {
            format!("{selected_count} selected")
        } else if count == 1 {
            "1 track".into()
        } else {
            format!("{count} tracks")
        };
        label(ui, r(x + 66., y, queue_width, 46.), &status, 13., SUB);
    }
    if filtered.is_empty() {
        let msg = if !q.is_empty() {
            "No matching tracks"
        } else if let Some(list) = browse.list {
            list.empty()
        } else if browse.open
            && app
                .library
                .crates()
                .get(browse.target)
                .is_some_and(|c| c.smart.is_some())
        {
            "No tracks in this smart crate. Open Rules to review or refresh it."
        } else if browse.open {
            "Choose All tracks, then Add to put a track in this crate."
        } else {
            "Drop files or folders here, or choose Import or Folder. Files stay in place."
        };
        text(ui, list.center(), Align2::CENTER_CENTER, msg, 14., SUB);
    }
    let mut action =
        if editing || browse.renaming_or_creating() || app.pads.is_some() || app.editor.is_some() {
            None
        } else {
            navigation::keys(ui, &filtered, &mut browse, search)
        };
    navigation::list(ui, &filtered, &browse, list.height()).show_rows(
        &mut rows,
        ROW_HEIGHT,
        filtered.len(),
        |ui, range| {
            app.prefer_visible_preview(range.clone().map(|pos| filtered.row(pos)));
            for i in range {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
                let id = filtered.row(i);
                let a = if let Some(list) = browse.list {
                    let slot = filtered.slot(i);
                    ui.push_id((list, slot, id), |ui| {
                        row(ui, rect, app, &filtered, &browse, i, &layout)
                    })
                    .inner
                } else {
                    row(ui, rect, app, &filtered, &browse, i, &layout)
                };
                if let Some(a) = a {
                    action = Some(a);
                }
            }
        },
    );
    if app.pads.is_some() && app.show_banks && !editing {
        let selection = match &filtered {
            table::Rows::All(count) => navigation::current(ui).filter(|i| i < count),
            _ => navigation::position(ui, &filtered, browse.list).map(|pos| filtered.row(pos)),
        };
        let pass = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| d.insert_temp(row::selection_id().with("scratch"), (pass, selection)));
    }
    match action {
        Some(Action::List(setlist::Edit::Queue(i))) => {
            selection::prepare(app, selection::ordered(ui, &filtered, i))
        }
        Some(Action::List(edit)) => edit.apply(app, ui),
        Some(Action::AddToCrate(target, i)) => {
            crates::add_tracks(app, target, selection::ordered(ui, &filtered, i))
        }
        Some(Action::Open(target, i)) => crates::containing::open(ui, target, i),
        Some(Action::Preview(i)) => app.request_preview(i),
        Some(Action::Claim(d)) => app.cancel_autoplay(d),
        Some(Action::Load(i, d)) => app.load_from_library(i, d),
        Some(Action::Toggle(i)) => match app.library.toggle_member(browse.target, i) {
            Ok(()) => app.mark_dirty(),
            Err(e) => app.message = e,
        },
        Some(Action::Relink(i)) => picker::relink(app, ui.ctx(), i),
        None => {}
    }
    app.library.selected_row = navigation::current(ui);
}

fn search(ui: &mut Ui, query: &mut String, end: f32, y: f32) -> Response {
    let mut field = ui.put(
        r(end - 264., y + 10., 217., 26.),
        TextEdit::singleline(query)
            .id_salt("library search")
            .hint_text("Search tracks or type:flac")
            .desired_width(205.),
    )
    .on_hover_text(
        "Cmd/Ctrl+F · Search tags, notes, key or filename. Combine filters like type:mp3 genre:house year:1997 added:2026-10.",
    );
    if !query.is_empty()
        && button(
            ui,
            r(end - 42., y + 10., 26., 26.),
            "clear search",
            "×",
            INK,
            CTRL,
        )
        .on_hover_text("Clear search")
        .clicked()
    {
        query.clear();
        field.mark_changed();
    }
    field
}
