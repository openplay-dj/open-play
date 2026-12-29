use super::*;

impl Query {
    fn live_rules<'a>(&self, library: &'a Library) -> Option<&'a crate::library::smart::Smart> {
        library
            .crates()
            .get(self.scope?)?
            .smart
            .as_ref()
            .filter(|s| s.live)
    }

    pub(super) fn resolve(
        self,
        library: &Library,
        cached: Option<Results>,
        change: Option<(u64, usize)>,
    ) -> Results {
        let cached = cached.filter(|last| last.query.scope == self.scope);
        let same_generation = cached
            .as_ref()
            .is_some_and(|last| last.query.generation == self.generation);
        if let (Some(last), Some((stamp, id))) = (&cached, change)
            && stamp == self.generation
            && last.query.generation.wrapping_add(1) == stamp
            && last.query.sort == self.sort
            && last.query.search == self.search
            && id < library.rows.len()
        {
            let mut last = cached.unwrap();
            last.query = self;
            last.update_one(library, id);
            return last;
        }

        // A sort or keystroke cannot change the membership or tie order.
        // On structural edits, build the sequence again from the crate tree.
        let order = if same_generation {
            cached.as_ref().and_then(|last| last.order.clone())
        } else {
            self.scope
                .and_then(|i| library.crate_members(i))
                .map(|ids| {
                    let ranks = self.live_rules(library).is_none().then(|| {
                        ids.iter()
                            .enumerate()
                            .map(|(rank, &id)| (id, rank))
                            .collect()
                    });
                    Arc::new(CrateOrder {
                        ids: ids.into(),
                        ranks,
                    })
                })
        };
        let rows = if self.search.is_empty() && self.sort.is_none() {
            order.as_ref().map_or_else(
                || Rows::All(library.rows.len()),
                |o| Rows::Ordered(o.ids.clone()),
            )
        } else if let Some(last) = cached
            && same_generation
            && last.query.sort == self.sort
            && self.search.starts_with(&last.query.search)
            && !self.search.contains(':')
            && let Rows::Ordered(ids) = last.rows
        {
            // Extending a plain word narrows an already sorted set. Completing
            // a field prefix like year:1997 can add results, so rescan it.
            let words: Vec<_> = self.search.split_whitespace().collect();
            Rows::Ordered(Arc::new(
                ids.iter()
                    .copied()
                    .filter(|&i| matches(&library.rows[i], &words))
                    .collect(),
            ))
        } else {
            let ids = order.as_ref().map_or_else(
                || (0..library.rows.len()).collect(),
                |o| o.ids.as_ref().clone(),
            );
            Rows::Ordered(self.filter_sort(library, ids, |i| i).into())
        };
        Results {
            rows,
            query: self,
            order,
        }
    }
}

impl CrateOrder {
    fn update_live(order: &mut Arc<Self>, id: usize, included: bool) {
        // Keep the unfiltered order current even for tracks hidden by search.
        match (order.ids.binary_search(&id), included) {
            (Ok(pos), false) => {
                Arc::make_mut(&mut Arc::make_mut(order).ids).remove(pos);
            }
            (Err(pos), true) => {
                Arc::make_mut(&mut Arc::make_mut(order).ids).insert(pos, id);
            }
            _ => {}
        }
    }
}

impl Results {
    fn update_one(&mut self, library: &Library, id: usize) {
        let Rows::Ordered(indices) = &mut self.rows else {
            self.rows = Rows::All(library.rows.len());
            return;
        };
        let row = &library.rows[id];
        let query = &self.query;
        let included = if let Some(rules) = query.live_rules(library)
            && let Some(order) = &mut self.order
        {
            let included = rules.matches(row);
            CrateOrder::update_live(order, id, included);
            if query.search.is_empty() && query.sort.is_none() {
                *indices = order.ids.clone();
                return;
            }
            included
        } else {
            true
        };
        let ranks = self.order.as_ref().and_then(|order| order.ranks.as_ref());
        if ranks.is_some_and(|r| !r.contains_key(&id)) {
            return;
        }
        let rank = |i: usize| ranks.map_or(i, |r| r[&i]);
        let old = indices.iter().position(|&i| i == id);
        if !included
            || (!query.search.is_empty()
                && !matches(row, &query.search.split_whitespace().collect::<Vec<_>>()))
        {
            if let Some(pos) = old {
                Arc::make_mut(indices).remove(pos);
            }
            return;
        }

        let name = query.sort.and_then(|(col, _)| col.sort_key(row));
        let precedes = |i: usize| {
            let other = &library.rows[i];
            let order = match query.sort {
                None => Ordering::Equal,
                Some((col, desc)) if col.text_sort() => {
                    compare(col.sort_key(other).as_deref(), name.as_deref(), desc)
                }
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
    pub(super) fn text_sort(self) -> bool {
        matches!(
            self,
            Self::Track | Self::Artist | Self::Album | Self::Type | Self::Comment | Self::Genre
        )
    }

    pub(super) fn sort_key(self, row: &Row) -> Option<String> {
        match self {
            Column::Track => Some(track_name(row).to_lowercase()),
            Column::Type => file_type(row).map(str::to_ascii_lowercase),
            Column::Genre => Some(row.tags.genre().trim().to_lowercase()),
            Column::Comment => Some(row.tags.comment.trim().to_lowercase()),
            Column::Artist => Some(row.tags.artist().to_lowercase()),
            Column::Album => Some(row.tags.album().to_lowercase()),
            _ => None,
        }
        .filter(|value| !value.is_empty())
    }

    pub(super) fn compare_rows(self, a: &Row, b: &Row, desc: bool) -> Ordering {
        use Column::*;
        match self {
            Bpm => compare(a.timing.fixed.or(a.bpm), b.timing.fixed.or(b.bpm), desc),
            Length => compare(
                (a.seconds > 0.).then_some(a.seconds),
                (b.seconds > 0.).then_some(b.seconds),
                desc,
            ),
            Key => compare(a.key.as_deref(), b.key.as_deref(), desc),
            Year => compare(a.tags.year, b.tags.year, desc),
            Added => compare(a.added.as_deref(), b.added.as_deref(), desc),
            Rating => compare(a.tags.rating, b.tags.rating, desc),
            Plays => compare(Some(a.plays), Some(b.plays), desc),
            Track | Artist | Album | Type | Comment | Genre => {
                unreachable!("text sorts use cached lowercase keys")
            }
        }
    }
}

pub(super) fn matches(row: &Row, words: &[&str]) -> bool {
    let filename = row.path.file_name().unwrap_or_default().to_string_lossy();
    // Words cannot cross field separators. Try the stored spelling before
    // case folding, so a filename hit needs no per-track search string.
    let fields = [
        filename.as_ref(),
        row.tags.title(),
        row.tags.artist(),
        row.tags.album(),
        &row.tags.comment,
        row.tags.genre(),
        &row.tags.composer,
        &row.tags.grouping,
        &row.tags.remixer,
        &row.tags.label,
        &row.tags.rating_emoji,
        &row.tags.whitelabel,
        row.key.as_deref().unwrap_or_default(),
    ];
    let contains = |field: &str, word: &str| {
        field.contains(word)
            || (field
                .bytes()
                .any(|b| b.is_ascii_uppercase() || !b.is_ascii())
                && field.to_lowercase().contains(word))
    };
    words.iter().all(|&word| match word.split_once(':') {
        Some(("type", ext)) => file_type(row).is_some_and(|kind| kind.eq_ignore_ascii_case(ext)),
        Some(("genre", tag)) => !tag.is_empty() && contains(row.tags.genre(), tag),
        Some(("year", value)) => {
            value.len() == 4
                && row
                    .tags
                    .year
                    .is_some_and(|year| value.parse::<u16>() == Ok(year))
        }
        // Stored dates are validated YYYY-MM-DD. Prefix length excludes partial components.
        Some(("added", date)) => {
            matches!(date.len(), 4 | 7 | 10)
                && row.added.as_deref().is_some_and(|d| d.starts_with(date))
        }
        _ => fields.iter().any(|field| contains(field, word)),
    })
}

#[test]
fn metadata_filters_rebuild_prefixes_and_keep_ties() {
    let mut lib = Library::open(None).unwrap();
    for title in ["a", "b", "c"] {
        lib.add(title.into());
    }
    let row = lib.edit_row(0);
    row.tags.library_genre = "Deep HOUSE".into();
    row.tags.genre = "Rock".into();
    row.tags.year = Some(1997);
    row.added = Some("2024-02-29".into());
    let mut q = Query {
        generation: 0,
        scope: None,
        search: "year:199".into(),
        sort: Some((Column::Genre, true)),
    };
    let before = q.clone().resolve(&lib, None, None);
    assert!(before.rows.is_empty());
    q.search = "year:1997 genre:house added:2024-02".into();
    let found = q.clone().resolve(&lib, Some(before), None);
    assert_eq!(found.rows.len(), 1);
    lib.edit_row(1).tags = lib.rows[0].tags.clone();
    lib.edit_row(1).added = lib.rows[0].added.clone();
    q.generation += 1;
    let after = q.clone().resolve(&lib, Some(found), Some((1, 1)));
    assert_eq!(after.rows.len(), 2);
    assert_eq!([after.rows.row(0), after.rows.row(1)], [0, 1]);
    assert_eq!(q.run(&lib), [0, 1]);
    for invalid in [
        "genre:rock",
        "genre:",
        "added:2024-0",
        "added:2024-02-30",
        "year:nope",
    ] {
        q.search = invalid.into();
        assert!(q.run(&lib).is_empty());
    }
}
