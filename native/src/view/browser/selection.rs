use super::*;
use std::{collections::HashSet, sync::Arc};
use table::Rows;

// The existing cursor owns deck shortcuts, scratch and persisted selection.
// Only additive library actions use the transient group.
#[derive(Clone)]
struct Group {
    anchor: usize,
    members: HashSet<usize>,
    scope: (Option<usize>, Option<setlist::List>),
    search: String,
    rows: Rows,
}

fn id() -> Id {
    row::selection_id().with("group")
}

fn group(ui: &Ui) -> Option<Arc<Group>> {
    ui.data(|d| d.get_temp(id()))
}

fn scope(browse: &crates::Browse) -> (Option<usize>, Option<setlist::List>) {
    (browse.open.then_some(browse.target), browse.list)
}

pub(super) fn clear(ui: &Ui) {
    ui.data_mut(|d| d.remove::<Arc<Group>>(id()));
}

pub(super) fn reconcile(ui: &Ui, browse: &crates::Browse, search: &str, rows: &Rows) -> usize {
    let Some(mut g) = group(ui) else { return 0 };
    if g.scope != scope(browse) || g.search != search {
        clear(ui);
        return 0;
    }
    // Prepare may shrink automatically when a deck starts. Only revisit
    // membership when the cached results change, never on every redraw.
    let unchanged = match (&g.rows, rows) {
        (Rows::All(a), Rows::All(b)) => a <= b,
        (Rows::Ordered(a), Rows::Ordered(b)) => Arc::ptr_eq(a, b),
        (Rows::Entries(a), Rows::Entries(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    if !unchanged {
        let visible = (0..rows.len())
            .map(|i| rows.row(i))
            .filter(|id| g.members.contains(id))
            .count();
        if visible != g.members.len() {
            clear(ui);
            return 0;
        }
        Arc::make_mut(&mut g).rows = rows.clone();
        ui.data_mut(|d| d.insert_temp(id(), g.clone()));
    }
    g.members.len()
}

pub(super) fn includes(ui: &Ui, row: usize) -> bool {
    group(ui).is_some_and(|g| g.members.contains(&row))
}

// Resolve membership once per command, in current display order, never by
// insertion order or a stale slot in a filtered crate.
pub(super) fn ordered(ui: &Ui, rows: &Rows, row: usize) -> Vec<usize> {
    let Some(g) = group(ui).filter(|g| g.members.contains(&row)) else {
        return vec![row];
    };
    (0..rows.len())
        .map(|i| rows.row(i))
        .filter(|i| g.members.contains(i))
        .collect()
}

pub(super) fn click(
    ui: &Ui,
    rows: &Rows,
    browse: &crates::Browse,
    at: usize,
    search: &str,
    secondary: bool,
) {
    let track = rows.row(at);
    if secondary && includes(ui, track) {
        return;
    }
    let mods = ui.input(|i| i.modifiers);
    let add = mods.matches_exact(Modifiers::COMMAND) || mods == Modifiers::CTRL;
    if secondary
        || matches!(browse.list, Some(setlist::List::History(_)))
        || (!add && mods != Modifiers::SHIFT)
    {
        navigation::select(ui, browse.list, track, rows.slot(at));
        return;
    }
    let cursor = navigation::position(ui, rows, browse.list).map(|i| rows.row(i));
    let prior = group(ui);
    let mut members = HashSet::new();
    let mut lead = track;
    let mut anchor = track;
    if add {
        if let Some(g) = prior {
            members.clone_from(&g.members);
        } else if let Some(id) = cursor {
            members.insert(id);
        }
        if !members.insert(track) {
            members.remove(&track);
            let remaining = (0..rows.len())
                .map(|i| rows.row(i))
                .find(|id| members.contains(id));
            let Some(first) = remaining else {
                clear(ui);
                ui.data_mut(|d| d.remove::<usize>(row::selection_id()));
                ui.ctx().request_repaint();
                return;
            };
            lead = cursor.filter(|id| members.contains(id)).unwrap_or(first);
            anchor = lead;
        }
    } else {
        let start = prior
            .map(|g| g.anchor)
            .or(cursor)
            .and_then(|id| (0..rows.len()).find(|&i| rows.row(i) == id))
            .unwrap_or(at);
        anchor = rows.row(start);
        members.extend((start.min(at)..=start.max(at)).map(|i| rows.row(i)));
    }
    navigation::select(ui, browse.list, lead, rows.slot(at));
    if members.len() > 1 {
        let g = Group {
            anchor,
            members,
            scope: scope(browse),
            search: search.into(),
            rows: rows.clone(),
        };
        ui.data_mut(|d| d.insert_temp(id(), Arc::new(g)));
    }
}

pub(super) fn prepare(app: &mut Studio, tracks: Vec<usize>) {
    let added = app.library.queue_tracks(tracks);
    if added > 0 {
        app.mark_dirty();
    }
    app.message = match added {
        0 => "Already in Prepare".into(),
        1 => "Added to Prepare".into(),
        n => format!("Added {n} to Prepare"),
    };
}
