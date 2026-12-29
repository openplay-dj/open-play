use super::chooser::{Choice, Setting};
use super::*;
use crate::library::{Crate, CrateSort};

pub(super) fn choose_parent(
    ui: &mut Ui,
    crates: &[Crate],
    current: usize,
    sort: CrateSort,
    picked: &mut Option<Choice>,
) {
    let c = &crates[current];
    ui.add(Label::new(format!("Parent for {}", c.name)).truncate());
    if ui
        .selectable_label(c.parent.is_none(), "Top level")
        .clicked()
    {
        *picked = Some(Choice::Parent(current, None));
        ui.close();
    }
    let mut excluded = vec![false; crates.len()];
    for (i, _) in Crate::ordered(crates, Some(current), true) {
        excluded[i] = true;
    }
    let choices: Vec<_> = Crate::ordered_by(crates, None, true, sort)
        .into_iter()
        .filter(|(i, _)| !excluded[*i])
        .collect();
    ScrollArea::vertical()
        .id_salt(("crate parents", current))
        .max_height(240.)
        .show_rows(ui, 24., choices.len(), |ui, range| {
            for pos in range {
                let (i, depth) = choices[pos];
                let name = &crates[i].name;
                ui.horizontal(|ui| {
                    ui.add_space(depth.min(6) as f32 * 12.);
                    let row = ui.add_sized(
                        [ui.available_width(), 24.],
                        Button::selectable(c.parent == Some(i), name).truncate(),
                    );
                    if row.on_hover_text(name).clicked() {
                        *picked = Some(Choice::Parent(current, Some(i)));
                        ui.close();
                    }
                });
            }
        });
    if ui.button("Cancel").clicked() {
        ui.close();
    }
}

pub(super) fn options(
    ui: &mut Ui,
    crates: &[Crate],
    current: usize,
    parent_id: Id,
    picked: &mut Option<Choice>,
) {
    let c = &crates[current];
    ui.horizontal(|ui| {
        if ui
            .button("Parent…")
            .on_hover_text("Move this crate and its subcrates together")
            .clicked()
        {
            ui.data_mut(|d| d.insert_temp(parent_id, true));
        }
        let name = c.parent.map_or("Top level", |i| crates[i].name.as_str());
        ui.add(Label::new(name).truncate()).on_hover_text(name);
    });
    if c.smart.is_none() && crates.iter().any(|child| child.parent == Some(current)) {
        let mut include = !c.direct_only;
        if ui
            .checkbox(&mut include, "Include subcrate tracks")
            .on_hover_text("Include manual subcrates once. Smart crate results stay separate.")
            .changed()
        {
            *picked = Some(Choice::Include);
            ui.close();
        }
    }
}

struct DragCrate(usize);

pub(in crate::view::browser) fn favorites(crates: &[Crate]) -> impl Iterator<Item = usize> {
    crates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.favorite.then_some(i))
}

pub(super) fn list(
    ui: &mut Ui,
    crates: &[Crate],
    current: usize,
    key: &str,
    reset: bool,
    enter: bool,
    sort: CrateSort,
) -> Option<Choice> {
    let matches = |c: &Crate| key.is_empty() || c.name.to_lowercase().contains(key);
    let mut rows = Crate::ordered_by(crates, None, !key.is_empty(), sort);
    rows.retain(|&(i, _)| matches(&crates[i]));
    let mut parents = vec![false; crates.len()];
    for p in crates.iter().filter_map(|c| c.parent) {
        parents[p] = true;
    }
    let shortcuts: Vec<_> = favorites(crates).filter(|&i| matches(&crates[i])).collect();
    if enter && rows.len() == 1 {
        ui.close();
        return Some(Choice::Select(rows[0].0));
    }
    ui.separator();
    if rows.is_empty() {
        ui.weak("No matching crates");
        return None;
    }
    if crates.iter().any(|c| c.parent.is_some()) {
        let root = ui
            .add_sized(
                [ui.available_width(), 22.],
                Label::new("Drop here for top level").sense(Sense::hover()),
            )
            .on_hover_text("Drop a crate here to move it to the top level");
        if let Some(child) = drag::drop_target::<DragCrate>(ui, &root) {
            return Some(Choice::Parent(child.0, None));
        }
    }
    let mut list = ScrollArea::vertical()
        .id_salt("choose crate")
        .max_height(190.);
    if reset {
        list = list.vertical_scroll_offset(0.);
    }
    let mut choice = None;
    list.show_rows(ui, 24., rows.len() + shortcuts.len(), |ui, range| {
        for pos in range {
            let shortcut = pos < shortcuts.len();
            let (i, depth) = if shortcut {
                (shortcuts[pos], 0)
            } else {
                rows[pos - shortcuts.len()]
            };
            let c = &crates[i];
            ui.horizontal(|ui| {
                ui.add_space(depth.min(6) as f32 * 12.);
                if !shortcut && key.is_empty() && parents[i] {
                    let (symbol, action) = if c.collapsed {
                        ("+", "Expand")
                    } else {
                        ("−", "Collapse")
                    };
                    let fold = ui.add_sized([24., 24.], Button::new(symbol));
                    let caption = format!("{action} {}", c.name);
                    fold.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &caption));
                    if fold.on_hover_text(caption).clicked() {
                        choice = Some(Choice::Settings(Setting::Fold(i)));
                    }
                }
                let prefix = if shortcut { "Favorite · " } else { "" };
                let label = match &c.smart {
                    Some(s) if s.live => format!("{prefix}{} · Live", c.name),
                    Some(_) => format!("{prefix}{} · Frozen · {}", c.name, c.tracks.len()),
                    None => format!("{prefix}{} · {}", c.name, c.tracks.len()),
                };
                let row = ui.add_sized(
                    [ui.available_width(), 24.],
                    Button::selectable(current == i, &label)
                        .sense(Sense::click_and_drag())
                        .truncate(),
                );
                color::tag(ui, &row, c.color);
                if drag::file_target(ui, &row) {
                    choice = Some(Choice::FileDrop(i));
                }
                row.dnd_set_drag_payload(DragCrate(i));
                if let Some(child) = drag::drop_target::<DragCrate>(ui, &row)
                    && child.0 != i
                {
                    choice = Some(Choice::Parent(child.0, Some(i)));
                }
                if row
                    .on_hover_text(if c.smart.is_some() {
                        format!("Smart crate · {label}. Drag onto another crate to nest.")
                    } else {
                        format!("{label} direct tracks. Drag onto another crate to nest.")
                    })
                    .clicked()
                {
                    choice = Some(Choice::Select(i));
                    ui.close();
                }
            });
        }
    });
    choice
}

#[test]
fn nested_crate_picker_folds_keeps_members_and_restores() {
    let file =
        std::env::temp_dir().join(format!("openplay-crate-tree-{}.json", std::process::id()));
    assert!(!file.exists());
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let child = app.library.create_crate("House").unwrap();
    let parent = app.library.create_crate("Night").unwrap();
    app.library.create_crate("Afternoon").unwrap();
    app.library.toggle_crate_favorite(parent).unwrap();
    let a = app.library.add("a.wav".into());
    let b = app.library.add("b.wav".into());
    app.library.append_tracks(parent, vec![b]).unwrap();
    app.library.append_tracks(child, vec![a, b]).unwrap();
    let ctx = Context::default();
    let frame = |app: &mut Studio, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(r(0., 0., 800., 600.)),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    toolbar(ui, app, r(30., 30., 560., 28.));
                });
            },
        )
    };
    let hit = |app: &mut Studio, label: &str| {
        frame(app, vec![]);
        let out = frame(app, vec![]);
        let pos = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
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
    hit(&mut app, "▾");
    hit(&mut app, "A–Z");
    assert_eq!(app.library.crate_sort, CrateSort::Name);
    let list = frame(&mut app, vec![]);
    let y = |name| {
        list.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => Some(t.pos.y),
                _ => None,
            })
            .unwrap()
    };
    assert!(y("Favorite · Night · 1") < y("Afternoon · 0"));
    assert!(y("Afternoon · 0") < y("House · 2"));
    assert!(y("House · 2") < y("Night · 1"));
    hit(&mut app, "Newest");
    assert_eq!(app.library.crate_sort, CrateSort::Newest);
    for label in ["Parent…", "Night"] {
        hit(&mut app, label);
    }
    assert_eq!(app.library.crates()[child].parent, Some(parent));
    assert_eq!(app.library.crate_members(parent).unwrap(), [b, a]);
    hit(&mut app, "▾");
    hit(&mut app, "−");
    assert!(app.library.crates()[parent].collapsed);
    assert_eq!(app.library.crate_members(parent).unwrap(), [b, a]);
    hit(&mut app, "Night · 1");
    hit(&mut app, "▾");
    hit(&mut app, "Include subcrate tracks");
    assert_eq!(app.library.crate_members(parent).unwrap(), [b]);
    app.library.save().unwrap();
    drop(app);
    let lib = crate::library::Library::open(Some(file.clone())).unwrap();
    assert_eq!(lib.crate_sort, CrateSort::Newest);
    assert!(lib.crates()[parent].collapsed && lib.crates()[parent].direct_only);
    assert_eq!(lib.crates()[child].parent, Some(parent));
    assert_eq!(lib.crates()[child].tracks, [a, b]);
    std::fs::remove_file(file).unwrap();
}
