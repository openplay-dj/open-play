use super::*;
use crate::view::browser::table::Rows;

pub(in crate::view::browser) fn menu(
    title: &Response,
    app: &Studio,
    row: usize,
    list: Option<setlist::List>,
) -> Option<Action> {
    let mut picked = None;
    title.context_menu(|ui| {
        if ui.button("Track details…").clicked() {
            details::open(ui, app, row);
            ui.close();
        }
        picked = setlist::menu(ui, app, row, list).map(Action::List);
        ui.separator();
        ui.label("Show in crate");
        ui.separator();
        let mut found = false;
        ScrollArea::vertical().max_height(220.).show(ui, |ui| {
            let crates = app.library.crates();
            for (i, _) in
                crate::library::Crate::ordered_by(crates, None, true, app.library.crate_sort)
            {
                let c = &crates[i];
                if c.contains_track(row, &app.library.rows[row]) {
                    found = true;
                    if ui.button(&c.name).clicked() {
                        picked = Some(Action::Open(i, row));
                        ui.close();
                    }
                }
            }
        });
        if !found {
            ui.weak("This track isn’t in a crate.");
        }
    });
    picked
}

pub(in crate::view::browser) fn open(ui: &Ui, target: usize, row: usize) {
    let id = ui.id().with("crate browser");
    ui.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Browse>(id);
        state.open = true;
        state.target = target;
        state.reveal = Some(row);
    });
    ui.ctx().request_repaint();
}

pub(in crate::view::browser) fn list(
    filtered: &Rows,
    reveal: Option<usize>,
    height: f32,
) -> ScrollArea {
    let list = ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(row) = reveal
        && let Some(i) = (0..filtered.len()).find(|&i| filtered.row(i) == row)
    {
        // Resolve only after the new crate inherits the active search and sort.
        let offset = (i as f32 + 0.5) * ROW_HEIGHT - height / 2.;
        return list.vertical_scroll_offset(offset.max(0.));
    }
    list
}
