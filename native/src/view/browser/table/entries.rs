use super::*;
use setlist::List;

#[derive(Clone)]
pub(in crate::view::browser) struct ListResults {
    pub(super) query: Query,
    list: List,
    len: usize,
    rows: Rows,
}

impl Query {
    pub(super) fn entries(self, ui: &Ui, library: &Library, list: List) -> Rows {
        let id = ui.id().with("setlist results");
        let len = match list {
            List::Prepare => library.prepared().len(),
            List::History(session) => history_export::selected(library, session).len(),
        };
        // A transport start appends a play without changing library metadata.
        // Manual edits also bump generation, even if the net length is unchanged.
        if let Some(last) = ui.data(|d| d.get_temp::<ListResults>(id))
            && last.list == list
            && last.len == len
            && last.query == self
        {
            return last.rows;
        }
        let entries = match list {
            List::Prepare => library
                .prepared()
                .iter()
                .enumerate()
                .map(|(slot, &row)| (row, slot))
                .collect(),
            List::History(session) => history_export::selected(library, session)
                .iter()
                .enumerate()
                .rev()
                .map(|(slot, play)| (play.row, slot))
                .collect(),
        };
        let rows = Rows::Entries(self.filter_sort(library, entries, |(row, _)| row).into());
        ui.data_mut(|d| {
            d.insert_temp(
                id,
                ListResults {
                    query: self,
                    list,
                    len,
                    rows: rows.clone(),
                },
            )
        });
        rows
    }
}
