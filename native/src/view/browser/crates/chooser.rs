use super::*;
use crate::library::Crate;

// Keep a separate query so picking a crate never erases a track search.
pub(super) fn pick(
    menu: &Response,
    crates: &[Crate],
    current: usize,
    query: &mut String,
) -> Option<usize> {
    menu.widget_info(|| WidgetInfo::labeled(WidgetType::Button, menu.enabled(), "Choose crate"));
    let mut picked = None;
    Popup::menu(menu)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(260.)
        .show(|ui| {
            let opening = menu.clicked();
            if opening {
                query.clear();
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
            // The common unfiltered case needs only the visible rows.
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
                    picked = Some(index(0));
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
            list.show_rows(ui, 24., len, |ui, range| {
                for pos in range {
                    let i = index(pos);
                    let c = &crates[i];
                    let label = format!("{} · {}", c.name, c.tracks.len());
                    let row = ui.add_sized(
                        [ui.available_width(), 24.],
                        Button::selectable(current == i, &label).truncate(),
                    );
                    if row.on_hover_text(label).clicked() {
                        picked = Some(i);
                        ui.close();
                    }
                }
            });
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
