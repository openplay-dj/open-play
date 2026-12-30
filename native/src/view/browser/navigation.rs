use super::*;
use setlist::List;
use table::Rows;

pub(super) type Entry = (Option<usize>, usize);

fn entry(list: Option<List>, slot: usize) -> Option<Entry> {
    match list {
        Some(List::History(session)) => Some((session, slot)),
        _ => None,
    }
}

pub(super) fn current(ui: &Ui) -> Option<usize> {
    ui.data(|d| d.get_temp::<usize>(row::selection_id()))
}

pub(super) fn restore(ui: &Ui, saved: Option<usize>, browse: &mut crates::Browse) {
    if current(ui) == saved {
        return;
    }
    selection::clear(ui);
    // A fresh library owns its row IDs. Never inherit keyboard focus or a
    // particular occurrence of a repeated song from another session.
    ui.data_mut(|d| {
        let id = row::selection_id();
        d.remove::<Option<Entry>>(id.with("history entry"));
        d.remove::<Id>(id.with("title focus"));
        d.remove::<usize>(id);
        if let Some(track) = saved {
            d.insert_temp(id, track);
        }
    });
    browse.reveal = saved;
}

pub(super) fn title_focus(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.insert_temp(row::selection_id().with("title focus"), id));
}

pub(super) fn select(ui: &Ui, list: Option<List>, track: usize, slot: usize) {
    selection::clear(ui);
    ui.data_mut(|d| {
        d.insert_temp(row::selection_id(), track);
        d.insert_temp(row::selection_id().with("history entry"), entry(list, slot));
    });
    ui.ctx().request_repaint();
}

pub(super) fn selected(ui: &Ui, list: Option<List>, track: usize, slot: usize) -> bool {
    ui.data(|d| {
        d.get_temp::<usize>(row::selection_id()) == Some(track)
            && entry(list, slot).is_none_or(|key| {
                d.get_temp::<Option<Entry>>(row::selection_id().with("history entry"))
                    .flatten()
                    == Some(key)
            })
    })
}

pub(super) fn position(ui: &Ui, rows: &Rows, list: Option<List>) -> Option<usize> {
    current(ui).and_then(|id| {
        (0..rows.len()).find(|&i| rows.row(i) == id && selected(ui, list, id, rows.slot(i)))
    })
}

enum Command {
    Search,
    Move(isize),
    Load(usize),
    Prepare,
}

fn command(input: &InputState) -> Option<Command> {
    if !input.focused
        || input.pointer.any_down()
        || input.pointer.any_released()
        || input
            .events
            .iter()
            .any(|e| matches!(e, Event::Ime(_) | Event::WindowFocused(false)))
    {
        return None;
    }
    input.events.iter().find_map(|e| {
        let Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = e
        else {
            return None;
        };
        match key {
            Key::ArrowUp if modifiers.is_none() => Some(Command::Move(-1)),
            Key::ArrowDown if modifiers.is_none() => Some(Command::Move(1)),
            Key::ArrowLeft | Key::ArrowRight
                if !repeat && modifiers.matches_exact(Modifiers::SHIFT) =>
            {
                Some(Command::Load(usize::from(*key == Key::ArrowRight)))
            }
            Key::P | Key::F
                if !repeat
                    && (modifiers.matches_exact(Modifiers::COMMAND)
                        || *modifiers == Modifiers::CTRL) =>
            {
                Some(if *key == Key::F {
                    Command::Search
                } else {
                    Command::Prepare
                })
            }
            _ => None,
        }
    })
}

// Resolve shortcuts against the whole filtered order, even when the selected
// title is outside the virtualized viewport. Hidden results are never loaded.
pub(super) fn keys(
    ui: &Ui,
    rows: &Rows,
    browse: &mut crates::Browse,
    search: Response,
) -> Option<Action> {
    if !search.enabled()
        || Popup::is_any_open(ui.ctx())
        || ui.memory(|m| m.top_modal_layer().is_some())
    {
        return None;
    }
    let key = ui.input(command)?;
    if let Some(id) = ui.memory(|m| m.focused()) {
        if Some(id) != ui.data(|d| d.get_temp::<Id>(row::selection_id().with("title focus"))) {
            return None;
        }
        // Keep egui directional focus from stepping onto another control.
        ui.memory_mut(|m| m.surrender_focus(id));
    }
    if rows.is_empty() && !matches!(key, Command::Search) {
        return None;
    }
    let at = position(ui, rows, browse.list);
    match key {
        Command::Search => {
            search.request_focus();
            None
        }
        Command::Move(step) => {
            let at = at.map_or(0, |i| i.saturating_add_signed(step).min(rows.len() - 1));
            let id = rows.row(at);
            select(ui, browse.list, id, rows.slot(at));
            browse.reveal = Some(id);
            None
        }
        Command::Prepare => Some(Action::List(setlist::Edit::Queue(rows.row(at?)))),
        Command::Load(dest) => Some(Action::Load(rows.row(at?), dest)),
    }
}

// Only re-center on explicit user changes. Background analysis must not fight scrolling.
pub(super) fn follow_selection(ui: &Ui, browse: &mut crates::Browse) {
    if browse.reveal.is_none() {
        browse.reveal = current(ui);
    }
}

pub(super) fn list(ui: &Ui, rows: &Rows, browse: &crates::Browse, height: f32) -> ScrollArea {
    // The same song can occur more than once in a session.
    if let Some(id) = browse.reveal
        && matches!(browse.list, Some(List::History(_)))
        && let Some(i) = (0..rows.len())
            .find(|&i| rows.row(i) == id && selected(ui, browse.list, id, rows.slot(i)))
    {
        let offset = (i as f32 + 0.5) * ROW_HEIGHT - height / 2.;
        return ScrollArea::vertical()
            .auto_shrink([false, false])
            .vertical_scroll_offset(offset.max(0.));
    }
    crates::containing::list(rows, browse.reveal, height)
}
