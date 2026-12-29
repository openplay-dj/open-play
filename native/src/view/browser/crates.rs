use super::*;
use crate::library::Library;

#[derive(Default, Clone)]
pub(super) struct Browse {
    pub target: usize,
    pub open: bool,
    draft: Option<Draft>,
}

#[derive(Clone)]
struct Draft {
    name: String,
    rename: bool,
    focus: bool,
    error: String,
}

impl Browse {
    pub fn filtered(&self, library: &Library, query: &str) -> Vec<usize> {
        let matches = |&i: &usize| {
            query.is_empty() || title(&library.rows[i].path).to_lowercase().contains(query)
        };
        if self.open
            && let Some(c) = library.crates().get(self.target)
        {
            c.tracks.iter().copied().filter(matches).collect()
        } else {
            (0..library.rows.len()).filter(matches).collect()
        }
    }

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

    fn controls(&mut self, ui: &mut Ui, app: &Studio, area: Rect) {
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
            if self.open { CTRL } else { BLUE },
        )
        .clicked()
        {
            self.open = false;
        }
        if let Some(c) = current {
            let rect = r(x + 80., y, area.width() - 252., 28.);
            let response = ui.put(
                rect,
                Button::new(RichText::new(&c.name).size(13.).color(INK))
                    .truncate()
                    .min_size(rect.size())
                    .fill(if self.open { BLUE } else { CTRL }),
            );
            if response
                .on_hover_text(format!("Open {} · {} tracks", c.name, c.tracks.len()))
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
            .on_hover_text("Choose crate");
            Popup::menu(&menu).width(236.).show(|ui| {
                ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                    for (index, c) in crates.iter().enumerate() {
                        if ui
                            .selectable_label(
                                index == self.target,
                                format!("{} · {}", c.name, c.tracks.len()),
                            )
                            .clicked()
                        {
                            self.target = index;
                            self.open = true;
                            ui.close();
                        }
                    }
                });
            });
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
    ui.data_mut(|d| d.insert_temp(id, state.clone()));
    state
}
