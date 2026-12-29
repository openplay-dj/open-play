mod smart;
use super::*;
use crate::checks::recovery::{fixture_wav, settle};
use std::time::Instant;

fn ids(rows: &Rows) -> Vec<usize> {
    (0..rows.len()).map(|i| rows.row(i)).collect()
}

#[test]
fn library_refresh_in_a_four_deck_mix() {
    let dir = std::env::temp_dir().join(format!("openplay-sorted-mix-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("decks.wav");
    let new = dir.join("night-incoming.wav");
    std::fs::write(&source, fixture_wav()).unwrap();
    std::fs::write(&new, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    let list = app.library.create_crate("Set").unwrap();
    for i in 0..10_000 {
        let id = app.library.add(dir.join(format!("night-{i:05}.wav")));
        let row = app.library.edit_row(id);
        row.tags.artist = "Test".into();
        row.seconds = 30. + (i % 90) as f64;
    }
    let incoming = app.library.add(new.clone());
    let child = app.library.create_crate("Closer").unwrap();
    app.library.set_parent(child, Some(list)).unwrap();
    app.library
        .append_tracks(list, (2001..=incoming).rev().collect())
        .unwrap();
    app.library
        .append_tracks(child, (1..=2001).rev().collect())
        .unwrap();
    app.audio.edit(|e| {
        for deck in &mut e.decks {
            deck.toggle();
        }
        for i in 1..4 {
            e.sync(i).unwrap();
        }
    });
    let mut q = Query {
        generation: app.generation,
        scope: Some(list),
        search: "night".into(),
        sort: Some((Column::Length, false)),
    };
    let prior = q.clone().resolve(&app.library, None, None);
    assert_eq!(prior.rows.row(10_000), incoming);
    let mut filtered = prior.clone();
    let began = Instant::now();
    for word in ["night-099", "night-0999", "night-09999", "night"] {
        let mut next = q.clone();
        next.search = word.into();
        filtered = next.resolve(&app.library, Some(filtered), None);
    }
    println!(
        "Nested crate search, four edits and length sorts {:?}",
        began.elapsed()
    );
    assert!(Arc::ptr_eq(
        prior.order.as_ref().unwrap(),
        filtered.order.as_ref().unwrap()
    ));
    assert_eq!(ids(&filtered.rows), ids(&prior.rows));
    let c = &app.library.crates()[list];
    let began = Instant::now();
    let mut total = 0;
    for id in 1..=2001 {
        total += usize::from(c.tracks.contains(&std::hint::black_box(id)));
    }
    println!("2001 direct membership checks {:?}", began.elapsed());
    assert_eq!(total, 1);
    app.hotcue(0, 0, false);
    assert_eq!(app.generation, q.generation);
    app.import(vec![new.clone()], false);
    settle(&mut app);
    assert!(!app.library.rows[incoming].overview.is_empty());
    assert_eq!(app.changed_row, Some((q.generation + 1, incoming)));
    q.generation = app.generation;
    let now = Instant::now();
    let patched = q
        .clone()
        .resolve(&app.library, Some(prior.clone()), app.changed_row);
    let incremental = now.elapsed();
    assert!(Arc::ptr_eq(
        prior.order.as_ref().unwrap(),
        patched.order.as_ref().unwrap()
    ));
    assert_eq!(patched.rows.row(0), incoming);
    let now = Instant::now();
    let expected = q.run(&app.library);
    println!(
        "10,001 tracks during muted A-D playback: changed row {incremental:?}, full query {:?}",
        now.elapsed()
    );
    assert_eq!(ids(&patched.rows), expected);
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks.iter().all(|d| d.position > 0. && d.playing));
        assert!(e.decks[1..].iter().all(|d| d.synced));
    });
    app.stop_all();
    drop(app);
    for f in [source, new] {
        std::fs::remove_file(f).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn library_refresh_follows_ties_membership_and_intervening_edits() {
    let mut lib = Library::open(None).unwrap();
    let set = lib.create_crate("Late").unwrap();
    for i in 0..5 {
        let id = lib.add(format!("item-{i}").into());
        let row = lib.edit_row(id);
        row.bpm = Some(120.);
        row.tags.artist = "Música".into();
    }
    let child = lib.create_crate("Lighting").unwrap();
    lib.append_tracks(set, vec![4, 1]).unwrap();
    lib.append_tracks(child, vec![1, 3, 0]).unwrap();
    lib.set_parent(child, Some(set)).unwrap();
    assert_eq!(lib.crate_members(set).unwrap(), [4, 1, 3, 0]);
    let mut q = Query {
        generation: 0,
        scope: Some(set),
        search: "música".into(),
        sort: Some((Column::Bpm, true)),
    };
    let mut result = q.clone().resolve(&lib, None, None);
    for (id, bpm, artist) in [
        (1, None, "Música"),
        (0, Some(130.), "Música"),
        (2, Some(130.), "Música"),
        (1, Some(120.), "Música"),
        (4, Some(120.), ""),
        (4, Some(120.), "Música"),
    ] {
        let row = lib.edit_row(id);
        row.bpm = bpm;
        row.tags.artist = artist.into();
        q.generation += 1;
        result = q
            .clone()
            .resolve(&lib, Some(result), Some((q.generation, id)));
        assert_eq!(ids(&result.rows), q.run(&lib));
    }
    lib.move_crate_track(set, 0, 1).unwrap();
    lib.edit_row(0).timing.fixed = Some(120.);
    q.generation += 2;
    result = q
        .clone()
        .resolve(&lib, Some(result), Some((q.generation, 0)));
    assert_eq!(ids(&result.rows), vec![1, 4, 3, 0]);
}

#[test]
fn sorted_search_keeps_crate_ids_and_uses_the_displayed_bpm() {
    let mut lib = Library::open(None).unwrap();
    let set = lib.create_crate("Opening").unwrap();
    for name in ["one", "two", "three", "four"] {
        lib.add(name.into());
    }
    for id in [3, 1, 0] {
        lib.toggle_member(set, id).unwrap();
    }
    lib.edit_row(0).bpm = Some(140.);
    lib.edit_row(1).bpm = Some(105.);
    lib.edit_row(1).timing.fixed = Some(150.);
    lib.edit_row(1).tags.artist = "Música".into();
    lib.edit_row(1).tags.album = "Night".into();
    lib.edit_row(1).key = Some("C#m".into());
    let mut query = Query {
        generation: 0,
        scope: Some(set),
        search: String::new(),
        sort: Some((Column::Bpm, false)),
    };
    assert_eq!(query.run(&lib), [0, 1, 3]);
    query.sort = Some((Column::Bpm, true));
    assert_eq!(query.run(&lib), [1, 0, 3]);
    query.sort = None;
    assert_eq!(query.run(&lib), [3, 1, 0]);
    query.search = "c#m música night two".into();
    assert_eq!(query.run(&lib), [1]);
}

#[test]
fn unfiltered_batches_use_only_the_current_count() {
    let mut library = Library::open(None).unwrap();
    let query = Query {
        generation: 0,
        scope: None,
        search: String::new(),
        sort: None,
    };
    assert!(query.rows(&library).is_empty());
    for name in ["one", "two", "three"] {
        let index = library.add(name.into());
        let view = query.rows(&library);
        assert!(matches!(view, Rows::All(_)));
        assert_eq!(view.row(view.len() - 1), index);
    }
    let sorted = Query {
        sort: Some((Column::Track, false)),
        ..query
    }
    .rows(&library);
    assert_eq!(sorted.row(1), 2);
}

#[test]
fn file_type_filter_sort_and_relink_preserve_crate_order() {
    let mut lib = Library::open(None).unwrap();
    let set = lib.create_crate("Set").unwrap();
    for path in [
        "one.Mp3",
        "two.mp3",
        "flac.wav",
        "four.FLAC",
        "no-extension",
    ] {
        let i = lib.add(path.into());
        lib.edit_row(i).tags.artist = "Noche".into();
    }
    lib.append_tracks(set, vec![4, 1, 3, 2, 0]).unwrap();
    let mut query = Query {
        generation: 1,
        scope: Some(set),
        search: "noche".into(),
        sort: Some((Column::Type, false)),
    };
    assert_eq!(query.run(&lib), [3, 1, 0, 2, 4]);
    query.sort = Some((Column::Type, true));
    assert_eq!(query.run(&lib), [2, 1, 0, 3, 4]);
    query.search = "flac".into();
    assert_eq!(query.run(&lib), [2, 3]);
    query.search = "noche typ".into();
    let partial = query.clone().resolve(&lib, None, None);
    assert!(partial.rows.is_empty());
    query.search = "noche type:flac".into();
    let result = query.clone().resolve(&lib, Some(partial), None);
    assert_eq!(ids(&result.rows), [3]);
    lib.relink(1, "moved.FlAc".into()).unwrap();
    query.generation += 1;
    let result = query.clone().resolve(&lib, Some(result), Some((2, 1)));
    assert_eq!(ids(&result.rows), [1, 3]);
    assert_eq!(ids(&result.rows), query.run(&lib));
    for field in Column::OPTIONAL {
        lib.columns.set_visible(field, true);
    }
    let layout = columns::Layout::new(r(0., 0., 970., 24.), &lib.columns);
    assert!(layout.title.width() >= 56.);
    assert!(layout.title.left() > 204.);
    assert_eq!(layout.cells().last().unwrap().1.right(), 970. - 332.);
}

#[test]
fn comment_edit_reorders_filtered_crate_without_moving_ties() {
    let mut lib = Library::open(None).unwrap();
    let set = lib.create_crate("Set").unwrap();
    for (i, comment) in ["club intro", "Club ending", "CLUB INTRO", "other"]
        .into_iter()
        .enumerate()
    {
        let id = lib.add(format!("song-{i}.wav").into());
        lib.edit_row(id).tags.comment = comment.into();
    }
    lib.append_tracks(set, vec![2, 0, 3, 1]).unwrap();
    let mut query = Query {
        generation: 1,
        scope: Some(set),
        search: "club".into(),
        sort: Some((Column::Comment, false)),
    };
    let result = query.clone().resolve(&lib, None, None);
    assert_eq!(ids(&result.rows), [1, 2, 0]);
    lib.edit_row(3).tags.comment = "Club break".into();
    query.generation += 1;
    let result = query.clone().resolve(&lib, Some(result), Some((2, 3)));
    assert_eq!(ids(&result.rows), [3, 1, 2, 0]);
    assert_eq!(ids(&result.rows), query.run(&lib));
    assert_eq!(lib.crate_members(set).unwrap(), [2, 0, 3, 1]);
}
