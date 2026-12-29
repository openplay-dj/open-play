use super::*;

mod chooser;
mod color;
pub(super) mod containing;
mod order;
mod tree;

#[derive(Default, Clone)]
pub(super) struct Browse {
    pub target: usize,
    pub open: bool,
    pub list: Option<setlist::List>,
    draft: Option<Draft>,
    find: String,
    pub reveal: Option<usize>,
}

#[derive(Clone)]
struct Draft {
    name: String,
    rename: bool,
    focus: bool,
    error: String,
}

impl Browse {
    fn edit(&mut self, ui: &mut Ui, app: &mut Studio, area: Rect) {
        let Some(draft) = &mut self.draft else { return };
        let x = area.left();
        let y = area.top();
        let end = area.right();
        let field = ui.put(
            r(x, y, area.width() - 158., 28.),
            TextEdit::singleline(&mut draft.name)
                .id_salt("crate name")
                .hint_text("Crate name")
                .char_limit(64),
        );
        if draft.focus {
            field.request_focus();
            draft.focus = false;
        }
        let submit = button(
            ui,
            r(end - 150., y, 72., 28.),
            "save crate",
            if draft.rename { "Save" } else { "Create" },
            INK,
            BLUE,
        )
        .clicked()
            || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        let cancel = button(
            ui,
            r(end - 72., y, 72., 28.),
            "cancel crate",
            "Cancel",
            INK,
            CTRL,
        )
        .clicked()
            || ui.input(|i| i.key_pressed(Key::Escape));
        if submit || cancel {
            if app.message == draft.error {
                app.message.clear();
            }
            if !cancel {
                let result = if draft.rename {
                    app.library
                        .rename_crate(self.target, &draft.name)
                        .map(|()| self.target)
                } else {
                    app.library.create_crate(&draft.name)
                };
                match result {
                    Ok(index) => {
                        self.target = index;
                        self.open = true;
                        app.mark_dirty();
                    }
                    Err(message) => {
                        draft.error = message.clone();
                        app.message = message;
                        draft.focus = true;
                        return;
                    }
                }
            }
            self.draft = None;
        }
    }

    fn controls(&mut self, ui: &mut Ui, app: &mut Studio, area: Rect) {
        let x = area.left();
        let y = area.top();
        let end = area.right();
        let crates = app.library.crates();
        let current = crates.get(self.target);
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
        }
        let can_order = self.open && current.is_some_and(|c| c.tracks.len() > 1);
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
            dropped = drag::crate_target(ui, &response);
            if response
                .on_hover_text(format!(
                    "Open {} · {} tracks. Drop a track title here to add it.",
                    c.name,
                    c.tracks.len()
                ))
                .clicked()
            {
                self.open = true;
            }
            let menu = button(
                ui,
                r(end - 170., y, 24., 28.),
                "choose crate",
                "▾",
                INK,
                CTRL,
            )
            .on_hover_text("Choose, nest, favorite, color, move or remove a crate");
            if let Some(choice) = chooser::pick(
                &menu,
                crates,
                self.target,
                &mut self.find,
                app.crate_order_busy(),
            ) {
                use crate::studio::CrateEdit;
                let edit = match choice {
                    chooser::Choice::Select(i) => {
                        self.target = i;
                        self.open = true;
                        return;
                    }
                    chooser::Choice::Parent(parent) => {
                        match app.library.set_parent(self.target, parent) {
                            Ok(()) => app.mark_dirty(),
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
        let rename = current.is_some()
            && button(
                ui,
                r(end - 64., y, 64., 28.),
                "rename crate",
                "Rename",
                INK,
                CTRL,
            )
            .clicked();
        if add || rename {
            self.draft = Some(Draft {
                name: current
                    .filter(|_| rename)
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                rename,
                focus: true,
                error: String::new(),
            });
        }
        if let (Some(row), Some(c)) = (dropped, current) {
            if c.tracks.contains(&row) {
                app.message = format!("Already in {}", c.name);
            } else {
                match app.library.append_tracks(self.target, vec![row]) {
                    Ok(message) => {
                        app.message = message;
                        app.mark_dirty();
                    }
                    Err(error) => app.message = error,
                }
            }
        }
        if can_order {
            order::order(ui, app, self.target, r(end - 234., y, 58., 28.));
        }
    }
}

pub(super) fn toolbar(ui: &mut Ui, app: &mut Studio, area: Rect) -> Browse {
    let id = ui.id().with("crate browser");
    let mut state = ui.data(|d| d.get_temp::<Browse>(id)).unwrap_or_default();
    if state.draft.is_some() {
        state.edit(ui, app, area);
    } else {
        state.controls(ui, app, area);
    }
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
            _ => Destination::NewCrates,
        };
        app.import_drop(drops, destination);
    }
}
