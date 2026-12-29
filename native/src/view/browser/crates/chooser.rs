use super::*;
use crate::library::Crate;
pub(super) enum Choice {
    Select(usize),
    Favorite,
    Color(Option<[u8; 3]>),
    Move(usize),
    Remove,
}

// Keep a separate query so picking a crate never erases a track search.
pub(super) fn pick(
    menu: &Response,
    crates: &[Crate],
    current: usize,
    query: &mut String,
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
            if opening {
                ui.data_mut(|d| d.remove::<Color32>(color_id));
                ui.data_mut(|d| d.remove::<String>(confirm));
                query.clear();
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
            let key = query.trim().to_lowercase();
            // Shortcuts point to existing crates. Count unique matches for Enter.
            let matches = (!key.is_empty()).then(|| {
                crates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.name.to_lowercase().contains(&key))
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            });
            let len = matches.as_ref().map_or(crates.len(), Vec::len);
            let index = |i| matches.as_ref().map_or(i, |ids| ids[i]);
            if !opening
                && field.lost_focus()
                && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Enter))
            {
                if len == 1 {
                    picked = Some(Choice::Select(index(0)));
                    ui.close();
                } else {
                    field.request_focus();
                }
            }
            ui.separator();
            if len == 0 {
                ui.weak("No matching crates");
                return;
            }
            let mut list = ScrollArea::vertical()
                .id_salt("choose crate")
                .max_height(210.);
            if opening || field.changed() {
                list = list.vertical_scroll_offset(0.);
            }
            let favorites: Vec<_> = (0..len)
                .map(index)
                .filter(|&i| crates[i].favorite)
                .collect();
            list.show_rows(ui, 24., len + favorites.len(), |ui, range| {
                for pos in range {
                    let (i, prefix) = match favorites.get(pos) {
                        Some(&i) => (i, "Favorite · "),
                        None => (index(pos - favorites.len()), ""),
                    };
                    let c = &crates[i];
                    let label = format!("{prefix}{} · {}", c.name, c.tracks.len());
                    let row = ui.add_sized(
                        [ui.available_width(), 24.],
                        Button::selectable(current == i, &label).truncate(),
                    );
                    color::tag(ui, &row, c.color);
                    if row.on_hover_text(label).clicked() {
                        picked = Some(Choice::Select(i));
                        ui.close();
                    }
                }
            });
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
                        picked = Some(Choice::Favorite);
                        ui.close();
                    }
                    ui.add(Label::new(format!("Selected · {}", c.name)).truncate());
                });
                if let Some(choice) = color::edit(ui, c.color, color_id) {
                    picked = Some(choice);
                }
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        for (title, offset) in [("Move up", -1), ("Move down", 1)] {
                            let dest = current
                                .checked_add_signed(offset)
                                .filter(|i| *i < crates.len());
                            if ui.add_enabled(dest.is_some(), Button::new(title)).clicked() {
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
    assert_eq!(frame(&mut app, vec![enter]), Some(wanted));
    assert!(!Popup::is_any_open(&ctx));
    assert_eq!(app.search, "bass");
    click(&mut app, pos2(48., 44.));
    assert_eq!(frame(&mut app, vec![]), None);
    assert_eq!(app.library.crates().len(), 41);
}
