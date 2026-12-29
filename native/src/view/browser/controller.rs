use super::*;
use crate::{library::Crate, studio::midi::BrowseAction};

fn blocked(ui: &Ui, app: &Studio, browse: &crates::Browse, editing: bool) -> bool {
    editing
        || !ui.is_enabled()
        || browse.renaming_or_creating()
        || app.pads.is_some()
        || app.editor.is_some()
        || app.restore_summary().is_some()
        || Popup::is_any_open(ui.ctx())
        || ui.memory(|m| m.top_modal_layer().is_some())
        || ui
            .memory(|m| m.focused())
            .is_some_and(|id| TextEdit::load_state(ui.ctx(), id).is_some())
        || ui.input(|i| {
            !i.focused
                || i.pointer.any_down()
                || i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Ime(_)
                            | Event::WindowFocused(false)
                            | Event::Key { pressed: true, .. }
                    )
                })
        })
}

fn step_crate(app: &mut Studio, browse: &mut crates::Browse, delta: i32) {
    let crates = app.library.crates();
    // Favorite shortcuts come first, even when their parent is folded.
    let tree = Crate::ordered_by(crates, None, false, app.library.crate_sort);
    let order: Vec<_> = crates::tree::favorites(crates)
        .chain(
            tree.into_iter()
                .filter_map(|(i, _)| (!crates[i].favorite).then_some(i)),
        )
        .collect();
    let at = if browse.open {
        order
            .iter()
            .position(|&i| i == browse.target)
            .map_or(0, |i| i + 1)
    } else {
        0
    };
    let next = at.saturating_add_signed(delta as isize).min(order.len());
    browse.open = next != 0;
    browse.list = None;
    if browse.open {
        browse.target = order[next - 1];
        app.message = format!("Browse crates · {}", crates[browse.target].name);
    } else {
        app.message = "Browse crates · All tracks".into();
    }
}

fn load(app: &mut Studio, id: usize, dest: usize) {
    if dest >= app.count || dest >= 2 {
        return;
    }
    if app.pending[dest].is_some()
        || app.held[dest]
        || app.audio.edit(|e| e.decks[dest].scratching())
    {
        app.message = "Finish loading, Cue or scratch before loading.".into();
        return;
    }
    // A hardware Load must never clone a playing source via Instant Doubles.
    app.request(id, dest);
}

pub(super) fn dispatch(ui: &Ui, app: &mut Studio, browse: &mut crates::Browse, editing: bool) {
    use BrowseAction::*;
    let focus_id = ui.id().with("MIDI crate focus");
    if app.midi.active().is_none() {
        ui.data_mut(|d| d.remove::<bool>(focus_id));
        return;
    }
    let Some(first) = app.midi.take_browse() else {
        return;
    };
    if blocked(ui, app, browse, editing) {
        while app.midi.take_browse().is_some() {}
        return;
    }
    let mut crates = ui
        .data(|d| d.get_temp::<bool>(focus_id))
        .unwrap_or_default();
    let mut cursor = None;
    let mut action = Some(first);
    while let Some(command) = action {
        action = app.midi.take_browse();
        match command {
            Backward
                if crates
                    && browse.open
                    && app
                        .library
                        .crates()
                        .iter()
                        .any(|c| c.parent == Some(browse.target)) =>
            {
                match app.library.toggle_fold(browse.target) {
                    Ok(()) => {
                        app.mark_settings_dirty();
                        let parent = &app.library.crates()[browse.target];
                        let state = if parent.collapsed {
                            "collapsed"
                        } else {
                            "expanded"
                        };
                        app.message = format!("{} {state}", parent.name);
                    }
                    Err(error) => app.message = error,
                }
                continue;
            }
            Focus | Backward => {
                crates = !crates;
                app.message = if crates {
                    "Browse crates"
                } else {
                    "Browse tracks"
                }
                .into();
                continue;
            }
            Step(0) => continue,
            PrepareOpen => {
                browse.open = false;
                browse.list = Some(setlist::List::Prepare);
                crates = false;
                app.message = "Browse tracks · Prepare".into();
            }
            Step(delta) if crates => {
                let current = browse.open.then_some(browse.target);
                let from_list = browse.list.is_some();
                step_crate(app, browse, delta);
                if !from_list && current == browse.open.then_some(browse.target) {
                    continue;
                }
                browse.reset_tracks(ui, app);
            }
            _ if crates => {
                app.message = "Switch to tracks to select a song.".into();
                continue;
            }
            _ => {
                let (rows, at) = cursor.get_or_insert_with(|| {
                    let rows = table::visible(ui, app, browse);
                    let at = navigation::position(ui, &rows, browse.list);
                    (rows, at)
                });
                if let Step(delta) = command {
                    if !rows.is_empty() {
                        let index = at
                            .map_or_else(
                                || delta.saturating_sub(1).max(0) as usize,
                                |i| i.saturating_add_signed(delta as isize),
                            )
                            .min(rows.len() - 1);
                        let id = rows.row(index);
                        navigation::select(ui, browse.list, id, rows.slot(index));
                        browse.reveal = Some(id);
                        *at = Some(index);
                    }
                } else if let Some(index) = *at {
                    let id = rows.row(index);
                    if let Load(deck) = command {
                        load(app, id, deck);
                    } else if matches!(command, PrepareAdd) {
                        let queued = app.library.prepared().contains(&id);
                        setlist::Edit::Queue(id).apply(app, ui);
                        app.message = if queued {
                            "Already in Prepare"
                        } else {
                            "Added to Prepare"
                        }
                        .into();
                    }
                } else {
                    app.message = "Select a visible track first.".into();
                }
                continue;
            }
        }
        // A crate change and a track step can arrive in one UI frame.
        cursor = None;
        browse.reveal = None;
        ui.data_mut(|d| d.insert_temp(ui.id().with("crate browser"), browse.clone()));
    }
    ui.data_mut(|d| d.insert_temp(focus_id, crates));
    ui.ctx().request_repaint();
}
