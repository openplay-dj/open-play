use super::*;
use crate::view::browser::table::Rows;

pub(in crate::view::browser) fn menu(
    title: &Response,
    app: &Studio,
    row: usize,
    list: Option<setlist::List>,
) -> Option<Action> {
    let mut picked = None;
    Popup::context_menu(title)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let batch = selection::includes(ui, row);
            let picker = ui.id().with(("add to crate", row));
            if title.secondary_clicked() {
                ui.data_mut(|d| d.remove::<bool>(picker));
            }
            if ui.data(|d| d.get_temp::<bool>(picker)).unwrap_or_default() {
                ui.set_width(260.);
                ui.add(
                    Label::new(if batch {
                        "Add selected tracks to crate".into()
                    } else {
                        format!("Add {} to crate", table::track_name(&app.library.rows[row]))
                    })
                    .truncate(),
                );
                if let Some(target) = destinations(ui, app, row, batch) {
                    picked = Some(Action::AddToCrate(target, row));
                    ui.close();
                }
                if ui.button("Back").clicked() {
                    ui.data_mut(|d| d.remove::<bool>(picker));
                }
                return;
            }
            if ui.button("Track details…").clicked() {
                details::open(ui, app, row);
                ui.close();
            }
            picked = setlist::menu(ui, app, row, list).map(Action::List);
            ui.separator();
            if ui
                .button(if batch {
                    "Add selection to crate…"
                } else {
                    "Add to crate…"
                })
                .clicked()
            {
                reset_destinations(ui, row);
                ui.data_mut(|d| d.insert_temp(picker, true));
                ui.ctx().request_repaint();
                return;
            }
            ui.label("Show in crate");
            ui.separator();
            let matches = containing_crates(&app.library, row);
            ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                for &i in &matches {
                    if ui.button(&app.library.crates()[i].name).clicked() {
                        picked = Some(Action::Open(i, row));
                        ui.close();
                    }
                }
            });
            if matches.is_empty() {
                ui.weak("This track isn’t in a crate.");
            }
        });
    picked
}

fn containing_crates(library: &crate::library::Library, row: usize) -> Vec<usize> {
    let crates = library.crates();
    let order = crate::library::Crate::ordered_by(crates, None, true, library.crate_sort);
    let mut visible = vec![false; crates.len()];
    // Visit children first. Only manual tracks propagate up the tree.
    // Smart rules and direct-only settings affect that view, not its ancestors.
    for &(i, _) in order.iter().rev() {
        let c = &crates[i];
        let direct = c.contains_track(row, &library.rows[row]);
        let inherited = visible[i];
        if (inherited || (direct && c.smart.is_none()))
            && let Some(parent) = c.parent
        {
            visible[parent] = true;
        }
        visible[i] = direct || (inherited && c.smart.is_none() && !c.direct_only);
    }
    order
        .into_iter()
        .filter_map(|(i, _)| visible[i].then_some(i))
        .collect()
}

pub(in crate::view::browser) fn reset_destinations(ui: &Ui, row: usize) {
    ui.data_mut(|d| d.remove::<String>(ui.id().with(("destinations", row))));
}

pub(in crate::view::browser) fn destinations(
    ui: &mut Ui,
    app: &Studio,
    row: usize,
    batch: bool,
) -> Option<usize> {
    let id = ui.id().with(("destinations", row));
    let stored = ui.data(|d| d.get_temp::<String>(id));
    let opening = stored.is_none();
    let mut query = stored.unwrap_or_default();
    let field = ui.add(
        TextEdit::singleline(&mut query)
            .id(id.with("filter"))
            .hint_text("Find crates")
            .char_limit(64)
            .desired_width(f32::INFINITY),
    );
    if opening {
        field.request_focus();
    }
    let key = query.trim().to_lowercase();
    ui.data_mut(|d| d.insert_temp(id, query));
    let crates = app.library.crates();
    let choices: Vec<_> =
        crate::library::Crate::ordered_by(crates, None, true, app.library.crate_sort)
            .into_iter()
            .filter(|&(i, _)| {
                crates[i].smart.is_none()
                    && (key.is_empty() || crates[i].name.to_lowercase().contains(&key))
            })
            .collect();
    if choices.is_empty() {
        ui.weak(if key.is_empty() {
            "Create a manual crate with + Crate."
        } else {
            "No matching manual crates."
        });
        return None;
    }
    let mut list = ScrollArea::vertical().id_salt(id).max_height(220.);
    if opening || field.changed() {
        list = list.vertical_scroll_offset(0.);
    }
    let mut picked = None;
    list.show_rows(ui, 24., choices.len(), |ui, range| {
        for pos in range {
            let (i, depth) = choices[pos];
            let c = &crates[i];
            let member = !batch && c.tracks.contains(&row);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(depth.min(6) as f32 * 12.);
                    let dest = ui
                        .add_enabled(
                            !member,
                            Button::selectable(member, &c.name)
                                .min_size(vec2(ui.available_width(), 24.))
                                .truncate(),
                        )
                        .on_disabled_hover_text("Already in this crate")
                        .on_hover_text(&c.name);
                    color::tag(ui, &dest, c.color);
                    if !member && (dest.clicked() || drag::track_target(ui, &dest) == Some(row)) {
                        picked = Some(i);
                    }
                });
            });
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

#[test]
fn show_in_crate_follows_manual_descendants_after_moves_and_reopen() -> Result<(), String> {
    use crate::library::{Crate, Library, smart::Smart};

    let file = std::env::temp_dir().join(format!("openplay-show-in-{}.json", std::process::id()));
    assert!(!file.exists());
    let mut lib = Library::open(Some(file.clone()))?;
    let slow = lib.add("slow.wav".into());
    let fast = lib.add("fast.wav".into());
    lib.edit_row(slow).bpm = Some(110.);
    lib.edit_row(fast).bpm = Some(130.);
    let leaf = lib.create_crate("House")?;
    lib.append_tracks(leaf, vec![slow])?;
    let parent = lib.create_crate("Night")?;
    let smart = lib.save_smart(None, "Fast", Smart::default())?;
    let root = lib.create_crate("Set")?;
    lib.set_parent(leaf, Some(parent))?;
    assert_eq!(containing_crates(&lib, slow), [parent, leaf]);

    let check = |lib: &Library| {
        for row in [slow, fast] {
            let expected: Vec<_> = Crate::ordered_by(lib.crates(), None, true, lib.crate_sort)
                .into_iter()
                .filter_map(|(i, _)| lib.crate_members(i).unwrap().contains(&row).then_some(i))
                .collect();
            assert_eq!(containing_crates(lib, row), expected);
        }
    };
    lib.set_parent(parent, Some(smart))?;
    lib.set_parent(smart, Some(root))?;
    lib.toggle_subcrates(parent)?;
    lib.toggle_fold(root)?;
    assert_eq!(containing_crates(&lib, slow), [root, leaf]);
    assert_eq!(containing_crates(&lib, fast), [smart]);
    assert!(lib.crates()[root].tracks.is_empty());
    check(&lib);
    lib.set_parent(leaf, Some(smart))?;
    lib.remove_crate(smart)?;
    check(&lib);
    lib.save()?;
    let reopened = Library::open(Some(file.clone()));
    std::fs::remove_file(file).unwrap();
    let reopened = reopened?;
    check(&reopened);
    assert_eq!(containing_crates(&reopened, slow), [root - 1, leaf]);
    assert_eq!(reopened.crates()[leaf].tracks, [slow]);
    Ok(())
}
