use super::*;
use crate::library::{Crate, CrateSort};
pub(super) enum Choice {
    Select(usize),
    FileDrop(usize),
    Settings(Setting),
    Parent(usize, Option<usize>),
    Include,
    Move(usize),
    Remove,
}

pub(super) enum Setting {
    Favorite,
    Sort(CrateSort),
    Color(Option<[u8; 3]>),
    Fold(usize),
}

impl Setting {
    pub(super) fn apply(
        self,
        lib: &mut crate::library::Library,
        index: usize,
    ) -> Result<(), String> {
        match self {
            Self::Sort(sort) => {
                lib.crate_sort = sort;
                Ok(())
            }
            Self::Favorite => lib.toggle_crate_favorite(index),
            Self::Color(color) => lib.set_crate_color(index, color),
            Self::Fold(i) => lib.toggle_fold(i),
        }
    }
}

// Typing here leaves the track search alone until a crate is opened.
pub(super) fn pick(
    menu: &Response,
    crates: &[Crate],
    current: usize,
    query: &mut String,
    sort: CrateSort,
    busy: bool,
) -> Option<Choice> {
    menu.widget_info(|| WidgetInfo::labeled(WidgetType::Button, menu.enabled(), "Choose crate"));
    let mut picked = None;
    Popup::menu(menu)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(260.)
        .show(|ui| {
            let opening = menu.clicked();
            let confirm = ui.id().with(("remove crate", current));
            let color_id = ui.id().with(("crate color", current));
            let parent_id = ui.id().with(("crate parent", current));
            if opening {
                ui.data_mut(|d| d.remove::<bool>(parent_id));
                ui.data_mut(|d| d.remove::<Color32>(color_id));
                ui.data_mut(|d| d.remove::<String>(confirm));
                query.clear();
            }
            if ui
                .data(|d| d.get_temp::<bool>(parent_id))
                .unwrap_or_default()
                && current < crates.len()
            {
                tree::choose_parent(ui, crates, current, sort, &mut picked);
                return;
            }
            if color::picker(ui, color_id, &mut picked) {
                return;
            }
            if let Some(name) = ui.data(|d| d.get_temp::<String>(confirm))
                && crates.get(current).is_some_and(|c| c.name == name)
            {
                ui.strong(format!("Remove “{name}”?"));
                ui.label("The songs stay in All tracks and on disk.");
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    if ui.add_enabled(!busy, Button::new("Remove crate")).clicked() {
                        picked = Some(Choice::Remove);
                        ui.close();
                    }
                });
                if busy {
                    ui.weak("Waiting for file registration.");
                }
                return;
            }
            let field = ui.add(
                TextEdit::singleline(query)
                    .id_salt("crate filter")
                    .char_limit(64)
                    .hint_text("Find crates"),
            );
            if opening {
                field.request_focus();
            }
            let mut mode = sort;
            ui.horizontal(|ui| {
                ui.label("Sort");
                for (value, label, tip) in [
                    (
                        CrateSort::Custom,
                        "Custom",
                        "Use manual order and enable Move up and Move down",
                    ),
                    (
                        CrateSort::Name,
                        "A–Z",
                        "Sort crates by name within each parent",
                    ),
                    (
                        CrateSort::Newest,
                        "Newest",
                        "Newest creation date first. Ties use custom order. Unknown dates last.",
                    ),
                ] {
                    if ui
                        .selectable_value(&mut mode, value, label)
                        .on_hover_text(tip)
                        .changed()
                    {
                        picked = Some(Choice::Settings(Setting::Sort(mode)));
                    }
                }
            });
            let key = query.trim().to_lowercase();
            let enter = !opening
                && field.lost_focus()
                && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Enter));
            if let Some(choice) = tree::list(
                ui,
                crates,
                current,
                &key,
                opening || field.changed() || mode != sort,
                enter,
                mode,
            ) {
                picked = Some(choice);
                return;
            }
            if enter {
                field.request_focus();
            }
            if key.is_empty()
                && let Some(c) = crates.get(current)
            {
                ui.separator();
                ui.horizontal(|ui| {
                    let mut favorite = c.favorite;
                    if ui
                        .checkbox(&mut favorite, "Favorite")
                        .on_hover_text("Show a shortcut at the top of the crate list")
                        .changed()
                    {
                        picked = Some(Choice::Settings(Setting::Favorite));
                        ui.close();
                    }
                    ui.add(Label::new(format!("Selected · {}", c.name)).truncate());
                });
                tree::options(ui, crates, current, parent_id, &mut picked);
                if let Some(choice) = color::edit(ui, c.color, color_id) {
                    picked = Some(choice);
                }
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        for (title, offset) in [("Move up", -1), ("Move down", 1)] {
                            let dest = Crate::sibling(crates, current, offset);
                            let manual = mode == CrateSort::Custom;
                            if ui
                                .add_enabled(manual && dest.is_some(), Button::new(title))
                                .on_disabled_hover_text(if manual {
                                    "No adjacent crate"
                                } else {
                                    "Choose Custom to reorder crates"
                                })
                                .clicked()
                            {
                                picked = dest.map(Choice::Move);
                                ui.close();
                            }
                        }
                        if ui.button("Remove…").clicked() {
                            ui.data_mut(|d| d.insert_temp(confirm, c.name.clone()));
                        }
                    });
                });
                if busy {
                    ui.weak("Waiting for file registration.");
                }
            }
        });
    picked
}

#[cfg(test)]
#[test]
fn crate_picker_filters_by_name_and_opens_the_original_index() {
    let mut app = Studio::new(4, None, false).unwrap();
    app.search = "bass".into();
    for i in 0..40 {
        app.library.create_crate(&format!("Set {i}")).unwrap();
    }
    let wanted = app.library.create_crate("Música tarde").unwrap();
    let ctx = Context::default();
    let frame = |app: &mut Studio, events| {
        let mut selected = None;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(r(0., 0., 800., 540.)),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let b = toolbar(ui, app, r(30., 30., 560., 28.));
                    selected = b.open.then_some(b.target);
                });
            },
        );
        selected
    };
    let click = |app: &mut Studio, pos: Pos2| {
        for pressed in [true, false] {
            frame(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    frame(&mut app, vec![]);
    click(&mut app, pos2(432., 44.));
    frame(&mut app, vec![]);
    assert_eq!(frame(&mut app, vec![Event::Text("SICA TAR".into())]), None);
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    assert_eq!(app.search, "bass");
    assert_eq!(frame(&mut app, vec![enter]), Some(wanted));
    assert!(!Popup::is_any_open(&ctx));
    assert!(app.search.is_empty());
    app.search = "jazz".into();
    click(&mut app, pos2(48., 44.));
    assert!(app.search.is_empty());
    assert_eq!(frame(&mut app, vec![]), None);
    assert_eq!(app.library.crates().len(), 41);
}
