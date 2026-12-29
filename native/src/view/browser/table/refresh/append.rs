use super::*;

impl Results {
    pub(super) fn appended(&self, library: &Library, stamp: u64, id: usize) -> bool {
        // Each live import registers one new row per generation. Metadata and
        // crate edits advance the generation without extending the library.
        // A backup can replace the entire prefix, even with a matching delta.
        let count = library.rows.len();
        self.query.scope.is_none()
            && matches!(self.rows, Rows::Ordered(_))
            && count > self.library_len
            && id == count - 1
            && stamp.wrapping_sub(self.query.generation) == (count - self.library_len) as u64
            && self
                .first
                .as_ref()
                .is_none_or(|old| old.ptr_eq(&Arc::downgrade(&library.rows[0])))
    }

    pub(super) fn append(&mut self, library: &Library) {
        let Rows::Ordered(old) = &mut self.rows else {
            unreachable!("only ordered searches and sorts merge new rows");
        };
        let tail = (self.library_len..library.rows.len()).collect();
        let fresh = self.query.filter_sort(library, tail, |i| i);
        if fresh.is_empty() {
            return;
        }
        let mut merged = Vec::with_capacity(old.len() + fresh.len());
        let mut rest = old.as_slice();
        if self.query.sort.is_some() {
            for id in fresh {
                // Both inputs are sorted. Copy runs without folding text keys
                // for every previous row, leaving old IDs first on every tie.
                let compare = self.query.compare_to(library, &library.rows[id]);
                let at = rest.partition_point(|&i| !compare(i).is_gt());
                merged.extend_from_slice(&rest[..at]);
                merged.push(id);
                rest = &rest[at..];
            }
            merged.extend_from_slice(rest);
        } else {
            merged.extend_from_slice(rest);
            merged.extend(fresh);
        }
        *old = Arc::new(merged);
    }
}

#[test]
fn sorted_batch_append_matches_full_and_rejects_intervening_edit() {
    use std::time::Instant;

    let mut lib = Library::open(None).unwrap();
    let mut query = Query {
        generation: 10_000,
        scope: None,
        search: "night".into(),
        sort: Some((Column::Artist, true)),
    };
    let add = |lib: &mut Library, i: usize| {
        let word = if i.is_multiple_of(7) { "day" } else { "night" };
        let id = lib.add(format!("{word}-{i}.wav").into());
        lib.edit_row(id).tags.artist = ["Música", "", "alpha", "Álvaro", "ALPHA"][i % 5].into();
    };
    for i in 0..10_000 {
        add(&mut lib, i);
    }
    let prior = query.clone().resolve(&lib, None, None);
    for i in 10_000..10_128 {
        add(&mut lib, i);
    }
    query.generation += 128;
    assert!(prior.appended(&lib, query.generation, 10_127));
    let now = Instant::now();
    let result = query
        .clone()
        .resolve(&lib, Some(prior), Some((query.generation, 10_127)));
    let elapsed = now.elapsed();
    let now = Instant::now();
    let expected = query.run(&lib);
    println!(
        "10k rows, 128 additions: merge {elapsed:?}, full query {:?}",
        now.elapsed()
    );
    let ids = |rows: &Rows| (0..rows.len()).map(|i| rows.row(i)).collect::<Vec<_>>();
    assert_eq!(ids(&result.rows), expected);

    lib.edit_row(1).tags.artist = "Zulu".into();
    add(&mut lib, 10_128);
    add(&mut lib, 10_129);
    query.generation += 3;
    assert!(!result.appended(&lib, query.generation, 10_129));
    let next = query
        .clone()
        .resolve(&lib, Some(result), Some((query.generation, 10_129)));
    assert_eq!(ids(&next.rows), query.run(&lib));
}
