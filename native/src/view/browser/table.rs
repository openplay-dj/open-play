mod entries;
mod refresh;
use super::*;
use crate::library::{Column, Library, Row};
pub(super) use entries::ListResults;
use std::{borrow::Cow, cmp::Ordering, sync::Arc};

#[derive(Clone, PartialEq)]
struct Query {
    generation: u64,
    scope: Option<usize>,
    search: String,
    sort: Option<(Column, bool)>,
}

#[derive(Clone)]
pub(super) struct Results {
    query: Query,
    rows: Rows,
    order: Option<Arc<CrateOrder>>,
    library_len: usize,
    first: Option<std::sync::Weak<Row>>,
}

#[derive(Clone)]
struct CrateOrder {
    ids: Arc<Vec<usize>>,
    // Live smart crates follow append-only library indices, including for ties.
    ranks: Option<std::collections::HashMap<usize, usize>>,
}

// The default view follows append-only library indices, even while a batch grows.
#[derive(Clone)]
pub(super) enum Rows {
    All(usize),
    Ordered(Arc<Vec<usize>>),
    Entries(Arc<Vec<(usize, usize)>>),
}

impl Rows {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::All(count) => *count,
            Self::Ordered(ids) => ids.len(),
            Self::Entries(entries) => entries.len(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn slot(&self, index: usize) -> usize {
        match self {
            Self::Entries(entries) => entries[index].1,
            _ => index,
        }
    }

    pub(super) fn row(&self, index: usize) -> usize {
        match self {
            Self::All(_) => index,
            Self::Ordered(ids) => ids[index],
            Self::Entries(entries) => entries[index].0,
        }
    }
}

pub(super) fn track_name(row: &Row) -> Cow<'_, str> {
    if row.tags.title().is_empty() {
        row.path.file_stem().unwrap_or_default().to_string_lossy()
    } else {
        Cow::Borrowed(row.tags.title())
    }
}

pub(super) fn file_type(row: &Row) -> Option<&str> {
    row.path.extension()?.to_str().filter(|ext| !ext.is_empty())
}

fn compare<T: PartialOrd>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    // Unanalyzed tracks stay below known values in either direction.
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if descending { order.reverse() } else { order }
        }
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        _ => Ordering::Equal,
    }
}

impl Query {
    #[cfg(test)]
    fn rows(&self, library: &Library) -> Rows {
        self.clone().resolve(library, None, None).rows
    }

    #[cfg(test)]
    fn run(&self, library: &Library) -> Vec<usize> {
        let ids = self
            .scope
            .and_then(|i| library.crate_members(i))
            .unwrap_or_else(|| (0..library.rows.len()).collect());
        self.filter_sort(library, ids, |i| i)
    }

    fn filter_sort<T: Copy>(
        &self,
        library: &Library,
        mut ids: Vec<T>,
        key: impl Fn(T) -> usize,
    ) -> Vec<T> {
        let rows = &library.rows;
        if !self.search.is_empty() {
            let words: Vec<_> = self.search.split_whitespace().collect();
            ids.retain(|&i| refresh::matches(&rows[key(i)], &words));
        }
        let Some((column, descending)) = self.sort else {
            return ids;
        };
        let text_key = |&i: &T| column.sort_key(&rows[key(i)]);
        if column.text_sort() {
            if descending {
                ids.sort_by_cached_key(|i| std::cmp::Reverse(text_key(i)));
            } else {
                ids.sort_by_cached_key(|i| {
                    let v = text_key(i);
                    (v.is_none(), v)
                });
            }
        } else {
            ids.sort_by(|&a, &b| column.compare_rows(&rows[key(a)], &rows[key(b)], descending));
        }
        ids
    }
}

struct View {
    id: Id,
    stored: Option<Results>,
    scope: Option<usize>,
    manual: bool,
    sort: Option<(Column, bool)>,
}
impl View {
    fn current(ui: &Ui, app: &Studio, browse: &crates::Browse) -> Self {
        let scope = browse.open.then_some(browse.target);
        let id = ui.id().with("library results");
        let stored = ui.data(|data| data.get_temp::<Results>(id));
        let manual = scope
            .and_then(|i| app.library.crates().get(i))
            .is_some_and(|c| c.smart.is_none());
        let sort = if let Some(list) = browse.list {
            ui.data(|d| d.get_temp::<ListResults>(ui.id().with("setlist results")))
                .filter(|prev| prev.list == list)
                .and_then(|prev| prev.query.sort)
        } else if manual {
            stored
                .as_ref()
                .filter(|last| last.query.scope == scope)
                .and_then(|last| last.query.sort)
        } else {
            app.library.track_sort
        };

        Self {
            id,
            stored,
            scope,
            manual,
            sort: sort.filter(|&(col, _)| app.library.columns.contains(col)),
        }
    }

    fn rows(self, ui: &Ui, app: &Studio, browse: &crates::Browse) -> Rows {
        let query = Query {
            generation: app.generation,
            scope: self.scope,
            search: app.search.trim().to_lowercase(),
            sort: self.sort,
        };
        if let Some(list) = browse.list {
            return query.entries(ui, &app.library, list);
        }
        if let Some(last) = &self.stored
            && last.query == query
        {
            return last.rows.clone();
        }
        let updated = query.resolve(&app.library, self.stored, app.changed_row);
        let rows = updated.rows.clone();
        ui.data_mut(|data| data.insert_temp(self.id, updated));
        rows
    }
}

pub(super) fn visible(ui: &Ui, app: &Studio, browse: &crates::Browse) -> Rows {
    View::current(ui, app, browse).rows(ui, app, browse)
}

// A move changes the crate's index but keeps the active view. Keep the old
// generation so the next query still rebuilds membership after the edit.
pub(super) fn move_crate_sort(ui: &Ui, from: usize, to: usize) {
    let id = ui.id().with("library results");
    ui.data_mut(|data| {
        if let Some(mut last) = data.get_temp::<Results>(id)
            && last.query.scope == Some(from)
        {
            last.query.scope = Some(to);
            data.insert_temp(id, last);
        }
    });
}

mod header;
pub(super) use header::header;

#[cfg(test)]
mod tests;
