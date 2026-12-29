use super::*;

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
