use super::*;

mod chooser;
mod color;
pub(super) mod containing;
mod manual;
mod order;
use manual::Draft;
pub(super) mod smart;
pub(super) mod tree;

#[derive(Default, Clone)]
pub(super) struct Browse {
    pub target: usize,
    drop_on_name: bool,
    pub open: bool,
    pub list: Option<setlist::List>,
    draft: Option<Draft>,
    find: String,
    pub reveal: Option<usize>,
    pub editing_smart: bool,
}

pub(super) fn add_track(app: &mut Studio, target: usize, row: usize) {
    if let Some(c) = app.library.crates().get(target)
        && c.tracks.contains(&row)
    {
        app.message = format!("Already in {}", c.name);
        return;
    }
    match app.library.append_tracks(target, vec![row]) {
        Ok(message) => {
            app.message = message;
            app.mark_dirty();
        }
        Err(error) => app.message = error,
    }
}

impl Browse {
    pub(super) fn reset_tracks(&mut self, ui: &Ui, app: &mut Studio) {
        app.search.clear();
        self.reveal = None;
        // The last result carries a manual crate's temporary sort. The
        // All tracks and smart crates share a saved library preference.
        ui.data_mut(|d| d.remove::<table::Results>(ui.id().with("library results")));
    }

    pub(super) fn renaming_or_creating(&self) -> bool {
        self.draft.is_some()
    }

    fn controls(&mut self, ui: &mut Ui, app: &mut Studio, area: Rect) {
        let x = area.left();
        let y = area.top();
        let end = area.right();
        if button(
            ui,
            r(x, y, 74., 28.),
            "all tracks",
            "All tracks",
            INK,
            if self.open || self.list.is_some() {
                CTRL
            } else {
                BLUE
            },
        )
        .clicked()
        {
            self.open = false;
            self.list = None;
            self.reset_tracks(ui, app);
        }
        let crates = app.library.crates();
        let current = crates.get(self.target);
        let mut open_current = false;
        let can_order =
            self.open && current.is_some_and(|c| c.smart.is_none() && c.tracks.len() > 1);
        let mut dropped = None;
        if let Some(c) = current {
            let rect = r(
                x + 80.,
                y,
                area.width() - 252. - if can_order { 62. } else { 0. },
                28.,
            );
            let response = ui.put(
                rect,
                Button::new(RichText::new(&c.name).size(13.).color(INK))
                    .truncate()
                    .min_size(rect.size())
                    .fill(if self.open { BLUE } else { CTRL }),
            );
            color::tag(ui, &response, c.color);
            let hint = if let Some(rules) = &c.smart {
                let mode = if rules.live { "Live" } else { "Frozen" };
                format!(
                    "{mode} smart crate · {}. Choose Rules to edit membership.",
                    c.name
                )
            } else {
                dropped = drag::track_target(ui, &response);
                format!(
                    "Open {} · {} tracks. Drop a track title here to add it.",
                    c.name,
                    c.tracks.len()
                )
            };
            if let Some(p) = drag::drop_position(ui)
                && response.rect.contains(p)
                && ui.is_enabled()
                && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
            {
                self.drop_on_name = true;
            }
            open_current = response.on_hover_text(hint).clicked();
            let menu = button(
                ui,
                r(end - 170., y, 24., 28.),
                "choose crate",
                "▾",
                INK,
                CTRL,
            )
            .on_hover_text("Choose or manage crates. Drag a track here to choose where to add it.");
            if let Some((target, row)) = drag::crate_picker(ui, &menu, app) {
                add_track(app, target, row);
                return;
            }
            if let Some(choice) = chooser::pick(
                &menu,
                crates,
                self.target,
                &mut self.find,
                app.library.crate_sort,
                app.crate_order_busy(),
            ) {
                use crate::studio::CrateEdit;
                let edit = match choice {
                    chooser::Choice::Select(i) => {
                        self.target = i;
                        self.open = true;
                        self.reset_tracks(ui, app);
                        return;
                    }
                    chooser::Choice::Parent(child, parent) => {
                        match app.library.set_parent(child, parent) {
                            Ok(()) => {
                                app.message = match parent {
                                    Some(p) => format!(
                                        "{} under {}",
                                        app.library.crates()[child].name,
                                        app.library.crates()[p].name
                                    ),
                                    None => {
                                        format!("{} at top level", app.library.crates()[child].name)
                                    }
                                };
                                app.mark_dirty();
                            }
                            Err(reason) => app.message = reason,
                        }
                        return;
                    }
                    chooser::Choice::Include => {
                        match app.library.toggle_subcrates(self.target) {
                            Ok(()) => app.mark_dirty(),
                            Err(reason) => app.message = reason,
                        }
                        return;
                    }
                    chooser::Choice::Settings(edit) => {
                        match edit.apply(&mut app.library, self.target) {
                            Ok(()) => app.mark_settings_dirty(),
                            Err(reason) => app.message = reason,
                        }
                        return;
                    }
                    chooser::Choice::Move(i) => CrateEdit::MoveTo(i),
                    chooser::Choice::Remove => CrateEdit::Remove,
                };
                match app.edit_crate_order(self.target, edit) {
                    Ok(()) => {
                        self.reveal = None;
                        if let CrateEdit::MoveTo(i) = edit {
                            self.target = i;
                        } else {
                            self.target = self
                                .target
                                .min(app.library.crates().len().saturating_sub(1));
                            if self.open {
                                app.set_autoplay(false);
                            }
                            self.open = false;
                        }
                    }
                    Err(reason) => app.message = reason,
                }
                return;
            }
        }
        let add = button(
            ui,
            r(end - 140., y, 70., 28.),
            "new crate",
            "+ Crate",
            ON,
            CTRL,
        )
        .clicked();
        let manage = button(
            ui,
            r(end - 64., y, 64., 28.),
            "manage crate",
            match current {
                None => "+ Smart",
                Some(c) if c.smart.is_some() => "Rules",
                _ => "Rename",
            },
            INK,
            CTRL,
        )
        .clicked();
        if manage {
            match current {
                None => return smart::open(ui, None),
                Some(c) if c.smart.is_some() => return smart::open(ui, Some((self.target, c))),
                _ => {}
            }
        }
        let rename = manage;
        if add || rename {
            self.draft = Some(Draft {
                name: current
                    .filter(|_| rename)
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                rename: rename.then_some(self.target),
                focus: true,
                error: String::new(),
            });
        }
        if open_current {
            self.open = true;
            self.reset_tracks(ui, app);
        }
        if let Some(row) = dropped {
            add_track(app, self.target, row);
        }
        if can_order {
            order::order(ui, app, self.target, r(end - 234., y, 58., 28.));
        }
    }
}

pub(super) fn toolbar(ui: &mut Ui, app: &mut Studio, area: Rect) -> Browse {
    let id = ui.id().with("crate browser");
    let mut state = ui.data(|d| d.get_temp::<Browse>(id)).unwrap_or_default();
    state.drop_on_name = false;
    if state.draft.is_some() {
        state.edit(ui, app, area);
    } else {
        state.controls(ui, app, area);
    }
    state.editing_smart = smart::show(ui, app, &mut state);
    if state.open {
        state.list = None;
    }
    let reveal = state.reveal.take();
    ui.data_mut(|d| d.insert_temp(id, state.clone()));
    state.reveal = reveal;
    state
}

pub(super) fn dropped(ui: &mut Ui, app: &mut Studio, area: Rect, browse: &Browse) {
    let drops: Vec<_> = ui.input_mut(|i| {
        std::mem::take(&mut i.raw.dropped_files)
            .into_iter()
            .filter_map(|f| f.path)
            .collect()
    });
    if !drops.is_empty() {
        use crate::studio::Destination;
        let destination = match super::drag::drop_position(ui) {
            Some(p) if area.contains(p) && p.y >= area.top() + 46. => {
                if browse.open {
                    Destination::Existing(browse.target)
                } else {
                    Destination::Library
                }
            }
            Some(_) if browse.drop_on_name => Destination::Existing(browse.target),
            _ => Destination::NewCrates,
        };
        app.import_drop(drops, destination);
    }
}
