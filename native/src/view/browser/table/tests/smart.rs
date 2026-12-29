use super::*;
use crate::library::smart::Smart;

#[test]
fn smart_membership_changes_survive_sort_and_search_reset() {
    let mut lib = Library::open(None).unwrap();
    for (name, bpm) in [
        ("night-a", 128.),
        ("night-b", 100.),
        ("day-c", 110.),
        ("night-d", 128.),
    ] {
        let id = lib.add(name.into());
        lib.edit_row(id).bpm = Some(bpm);
    }
    let live = lib.save_smart(None, "Live", Smart::default()).unwrap();
    let frozen = lib
        .save_smart(
            None,
            "Frozen",
            Smart {
                live: false,
                ..Default::default()
            },
        )
        .unwrap();
    let mut query = Query {
        generation: 1,
        scope: Some(live),
        search: "night".into(),
        sort: Some((Column::Bpm, true)),
    };
    let mut result = query.clone().resolve(&lib, None, None);
    assert_eq!(ids(&result.rows), [0, 3]);
    let initial = result.clone();
    for (id, fixed, expected) in [
        (1, Some(128.), &[0, 1, 3][..]),
        (2, Some(135.), &[0, 1, 3]),
        (3, Some(140.), &[3, 0, 1]),
        (0, Some(98.), &[3, 1]),
    ] {
        lib.edit_row(id).timing.fixed = fixed;
        query.generation += 1;
        result = query
            .clone()
            .resolve(&lib, Some(result), Some((query.generation, id)));
        assert_eq!(ids(&result.rows), expected);
        assert_eq!(ids(&result.rows), query.run(&lib));
    }
    assert_eq!(ids(&initial.rows), [0, 3]);
    assert_eq!(initial.order.unwrap().ids.as_slice(), &[0, 3]);
    query.search.clear();
    query.sort = None;
    result = query.clone().resolve(&lib, Some(result), None);
    assert_eq!(ids(&result.rows), [1, 2, 3]);

    lib.edit_row(1).timing.fixed = None;
    query.generation += 1;
    result = query
        .clone()
        .resolve(&lib, Some(result), Some((query.generation, 1)));
    assert_eq!(ids(&result.rows), [2, 3]);

    let mut snapshot = Query {
        scope: Some(frozen),
        ..query.clone()
    }
    .resolve(&lib, None, None);
    lib.edit_row(1).timing.fixed = Some(148.);
    query.generation += 1;
    let change = Some((query.generation, 1));
    result = query.clone().resolve(&lib, Some(result), change);
    snapshot = Query {
        scope: Some(frozen),
        ..query
    }
    .resolve(&lib, Some(snapshot), change);
    assert_eq!(ids(&result.rows), [1, 2, 3]);
    assert_eq!(ids(&snapshot.rows), [0, 3]);
}
