use super::*;

#[derive(Clone)]
pub(super) struct Draft {
    pub(super) name: String,
    // Show in crate can switch the browser target while the editor is open.
    pub(super) rename: Option<usize>,
    pub(super) focus: bool,
    pub(super) error: String,
}

impl Browse {
    pub(super) fn edit(&mut self, ui: &mut Ui, app: &mut Studio, area: Rect) {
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
            if draft.rename.is_some() {
                "Save"
            } else {
                "Create"
            },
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
                let result = if let Some(target) = draft.rename {
                    app.library
                        .rename_crate(target, &draft.name)
                        .map(|()| target)
                } else {
                    app.library.create_crate(&draft.name)
                };
                match result {
                    Ok(index) => {
                        if !self.open || self.target != index {
                            self.reset_tracks(ui, app);
                        }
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
}
