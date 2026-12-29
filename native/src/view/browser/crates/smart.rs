use super::*;
use crate::library::{
    Crate,
    smart::{Field, MAX_RULES, MAX_VALUE, Operator, Rule, Smart},
};

#[derive(Clone)]
struct Draft {
    original: Option<(usize, String)>,
    name: String,
    smart: Smart,
    error: Option<String>,
    focus_name: bool,
    focus_rule: bool,
}

fn id() -> Id {
    Id::new("smart crate editor")
}

pub(in crate::view::browser) fn open(ui: &Ui, current: Option<(usize, &Crate)>) {
    let (original, name, smart) = match current {
        Some((index, c)) => {
            let Some(smart) = c.smart.clone() else { return };
            (Some((index, c.name.clone())), c.name.clone(), smart)
        }
        None => (None, "Smart collection".to_owned(), Smart::default()),
    };
    let draft = Draft {
        original,
        name,
        smart,
        error: None,
        focus_name: true,
        focus_rule: false,
    };
    ui.data_mut(|d| d.insert_temp(id(), Some(draft)));
    ui.ctx().request_repaint();
}

fn value_id(index: usize) -> Id {
    id().with(("rule", index))
}

fn rule_row(ui: &mut Ui, index: usize, rule: &mut Rule, focus: bool, removable: bool) -> bool {
    let n = index + 1;
    let caption = ui.label(format!("Rule {n}"));
    ComboBox::from_id_salt("field")
        .width(153.)
        .selected_text(rule.field.label())
        .show_ui(ui, |ui| {
            for &field in Field::ALL {
                ui.selectable_value(&mut rule.field, field, field.label());
            }
        })
        .response
        .labelled_by(caption.id);
    ComboBox::from_id_salt("operator")
        .width(148.)
        .selected_text(rule.op.label())
        .show_ui(ui, |ui| {
            for &op in Operator::ALL {
                ui.selectable_value(&mut rule.op, op, op.label());
            }
        })
        .response
        .labelled_by(caption.id);
    let response = ui
        .add(
            TextEdit::singleline(&mut rule.value)
                .id(value_id(index))
                .desired_width(165.)
                .char_limit(MAX_VALUE + 1)
                .hint_text(if rule.field == Field::Added {
                    "YYYY-MM-DD"
                } else if rule.field.numeric() || rule.op.numeric() {
                    "Number"
                } else {
                    "Text"
                }),
        )
        .labelled_by(caption.id);
    if focus {
        response.request_focus();
        response.scroll_to_me(Some(Align::Center));
    }
    let remove = ui.add_enabled(removable, Button::new("Remove"));
    remove.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, removable, format!("Remove rule {n}"))
    });
    remove.clicked()
}

impl Draft {
    fn rules(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Match");
            ui.radio_value(&mut self.smart.any, false, "All rules");
            ui.radio_value(&mut self.smart.any, true, "Any rule");
            ui.separator();
            ui.checkbox(&mut self.smart.live, "Live update");
        });
        let rules = &mut self.smart.rules;
        let count = rules.len();
        let mut removed = None;
        ScrollArea::vertical().max_height(258.).show(ui, |ui| {
            for (i, rule) in rules.iter_mut().enumerate() {
                let focus = self.focus_rule && i + 1 == count;
                let remove = ui
                    .push_id(i, |ui| {
                        ui.horizontal(|ui| rule_row(ui, i, rule, focus, count > 1))
                            .inner
                    })
                    .inner;
                if remove {
                    removed = Some(i);
                }
            }
        });
        self.focus_rule = false;
        if let Some(i) = removed {
            // A shifted row must not inherit the previous rule's undo history.
            ui.data_mut(|d| {
                for j in i..count {
                    d.remove::<text_edit::TextEditState>(value_id(j));
                }
            });
            rules.remove(i);
        }
        if ui
            .add_enabled(rules.len() < MAX_RULES, Button::new("Add rule"))
            .clicked()
        {
            rules.push(Rule {
                field: Field::Artist,
                op: Operator::Contains,
                value: String::new(),
            });
            self.focus_rule = true;
        }
    }

    fn form(&mut self, ui: &mut Ui, app: &Studio) -> (bool, bool) {
        let creating = self.original.is_none();
        ui.set_width(648.);
        ui.heading(if creating {
            "New smart crate"
        } else {
            "Edit smart crate"
        });
        ui.horizontal(|ui| {
            let label = ui.label("Name");
            let mut field = TextEdit::singleline(&mut self.name)
                .id(id().with("name"))
                .desired_width(f32::INFINITY)
                .char_limit(64)
                .show(ui);
            let name = field.response.labelled_by(label.id);
            if name.changed() {
                self.error = None;
            }
            if self.focus_name {
                name.request_focus();
                field
                    .state
                    .cursor
                    .set_char_range(Some(text::CCursorRange::select_all(&field.galley)));
                field.state.store(ui.ctx(), name.id);
                self.focus_name = false;
            }
        });
        ui.separator();
        self.rules(ui);
        ui.small(if self.smart.live {
            "Matches update as tracks are added or changed. Rules use the whole library."
        } else {
            "Saving takes a snapshot of all matching tracks. Refresh membership to update it later."
        });
        let stale = self.original.as_ref().is_some_and(|(index, name)| {
            app.library
                .crates()
                .get(*index)
                .is_none_or(|c| c.name != *name || c.smart.is_none())
        });
        let issue = if stale {
            Some("This crate changed. Cancel and reopen its rules.".to_string())
        } else if self.name.trim().is_empty() {
            Some("Enter a crate name.".to_string())
        } else {
            self.smart.validate().err()
        };
        if let Some(message) = issue.as_ref().or(self.error.as_ref()) {
            ui.colored_label(GOLD, message);
        }
        let action = if creating {
            "Create crate"
        } else if self.smart.live {
            "Save crate"
        } else {
            "Refresh membership"
        };
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let submit = ui
                .add_enabled(issue.is_none(), Button::new(action).fill(BLUE))
                .clicked();
            (submit, ui.button("Cancel").clicked())
        })
        .inner
    }
}

pub(super) fn show(ui: &Ui, app: &mut Studio, browse: &mut Browse) -> bool {
    let ctx = ui.ctx();
    let Some(mut draft) = ctx
        .data_mut(|d| d.remove_temp::<Option<Draft>>(id()))
        .flatten()
    else {
        return false;
    };
    let modal = Modal::new(id()).show(ctx, |ui| draft.form(ui, app));
    let (submit, cancel) = modal.inner;
    let mut close = cancel || modal.should_close();
    if submit && !close {
        let index = draft.original.as_ref().map(|(i, _)| *i);
        match app
            .library
            .save_smart(index, &draft.name, draft.smart.clone())
        {
            Ok(i) => {
                if !browse.open || browse.target != i {
                    browse.reset_tracks(ui, app);
                }
                browse.target = i;
                browse.open = true;
                browse.list = None;
                browse.reveal = None;
                app.mark_dirty();
                close = true;
            }
            Err(error) => draft.error = Some(error),
        }
    }
    if close {
        ctx.data_mut(|d| {
            d.remove::<text_edit::TextEditState>(id().with("name"));
            for i in 0..draft.smart.rules.len() {
                d.remove::<text_edit::TextEditState>(value_id(i));
            }
        });
        ctx.request_repaint();
    } else {
        ctx.data_mut(|d| d.insert_temp(id(), Some(draft)));
    }
    true
}
