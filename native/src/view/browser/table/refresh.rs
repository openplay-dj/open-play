use super::*;

impl Query {
    pub(super) fn resolve(
        self,
        library: &Library,
        cached: Option<Results>,
        change: Option<(u64, usize)>,
    ) -> Results {
        if let (Some(mut last), Some((stamp, id))) = (cached, change)
            && stamp == self.generation
            && last.query.generation.wrapping_add(1) == stamp
            && last.query.scope == self.scope
            && last.query.sort == self.sort
            && last.query.search == self.search
            && id < library.rows.len()
        {
            last.query = self;
            last.update_one(library, id);
            return last;
        }

        // Stable ties in a manually sequenced crate follow the DJ's order,
        // including descending sorts. All Tracks already uses the row ID.
        let order = self.scope.and_then(|i| library.crates().get(i)).map(|c| {
            Arc::new(
                c.tracks
                    .iter()
                    .enumerate()
                    .map(|(rank, &id)| (id, rank))
                    .collect(),
            )
        });
        Results {
            rows: self.rows(library),
            query: self,
            order,
        }
    }
}

impl Results {
    fn update_one(&mut self, library: &Library, id: usize) {
        let Rows::Ordered(indices) = &mut self.rows else {
            self.rows = Rows::All(library.rows.len());
            return;
        };
        let ranks = self.order.as_deref();
        if ranks.is_some_and(|r| !r.contains_key(&id)) {
            return;
        }
        let rank = |i: usize| ranks.map_or(i, |r| r[&i]);
        let row = &library.rows[id];
        let query = &self.query;
        let old = indices.iter().position(|&i| i == id);
        if !query.search.is_empty()
            && !matches(row, &query.search.split_whitespace().collect::<Vec<_>>())
        {
            if let Some(pos) = old {
                Arc::make_mut(indices).remove(pos);
            }
            return;
        }

        let name =
            matches!(query.sort, Some((Column::Track, _))).then(|| track_name(row).to_lowercase());
        let precedes = |i: usize| {
            let other = &library.rows[i];
            let order = match query.sort {
                None => Ordering::Equal,
                Some((Column::Track, desc)) => compare(
                    Some(track_name(other).to_lowercase().as_str()),
                    name.as_deref(),
                    desc,
                ),
                Some((column, desc)) => column.compare_rows(other, row, desc),
            };
            order.then_with(|| rank(i).cmp(&rank(id))).is_lt()
        };
        // Most completed tracks keep their position. Don't copy the visible
        // list if the changed row still belongs between its two neighbors.
        if let Some(pos) = old
            && (pos == 0 || precedes(indices[pos - 1]))
            && indices.get(pos + 1).is_none_or(|&i| !precedes(i))
        {
            return;
        }
        let ids = Arc::make_mut(indices);
        if let Some(pos) = old {
            ids.remove(pos);
        }
        let at = ids.partition_point(|&i| precedes(i));
        ids.insert(at, id);
    }
}

impl Column {
    pub(super) fn compare_rows(self, a: &Row, b: &Row, desc: bool) -> Ordering {
        match self {
            Column::Bpm => compare(a.timing.fixed.or(a.bpm), b.timing.fixed.or(b.bpm), desc),
            Column::Length => compare(
                (a.seconds > 0.).then_some(a.seconds),
                (b.seconds > 0.).then_some(b.seconds),
                desc,
            ),
            Column::Key => compare(a.key.as_deref(), b.key.as_deref(), desc),
            Column::Track => unreachable!("title sorts use cached lowercase keys"),
        }
    }
}
