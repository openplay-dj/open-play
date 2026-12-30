use super::*;

#[test]
fn library_load_waits_for_paused_scratch_and_slice_on_d() {
    let dir = std::env::temp_dir().join(format!("openplay-library-hold-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let next = dir.join("next.wav");
    let old = dir.join("old.wav");
    for path in [&next, &old] {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(
        vec![next.clone(), next.clone(), next.clone(), old.clone()],
        true,
    );
    recovery::settle(&mut app);
    for d in [0, 3] {
        app.change_grid(
            d,
            studio::timing::Timing {
                fixed: Some(120.),
                ..Default::default()
            },
        );
    }
    for d in 0..3 {
        app.act(d, engine::Deck::toggle);
        if d > 0 {
            app.sync_deck(d).unwrap();
        }
    }
    let incoming = app.library.index(&next).unwrap();
    let epochs = app.deck_epoch;
    app.begin_scratch(3).unwrap();
    app.scratch_to(3, 0.5, 1.);
    app.load_from_library(incoming, 3);
    assert_eq!(app.pending[3], None);
    assert_eq!(app.deck_epoch, epochs);
    assert!(app.audio.inspect(|e| e.decks[3].scratching()));
    app.end_scratch(3);

    app.set_instant_doubles(true);
    app.audio.edit(|e| e.decks[3].begin_slice(8, 2, 2)).unwrap();
    app.load_from_library(incoming, 3);
    assert_eq!(app.loaded[3].as_ref(), Some(&old));
    assert_eq!(app.deck_epoch, epochs);
    app.audio.edit(|e| {
        assert!(e.decks[3].slicing() && !e.decks[3].playing);
        e.decks[3].end_roll();
    });

    // A new gesture acquired during decode must also survive the handoff.
    app.set_instant_doubles(false);
    app.load_from_library(incoming, 3);
    assert_eq!(app.pending[3], Some(incoming));
    app.audio.edit(|e| e.decks[3].begin_slice(8, 2, 2)).unwrap();
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&old));
    app.audio.edit(|e| {
        assert!(e.decks[3].slicing());
        e.decks[3].end_roll();
    });
    app.load_from_library(incoming, 3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&next));
    assert_eq!(app.deck_epoch[..3], epochs[..3]);
    app.audio.inspect(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks[1].synced && e.decks[2].synced);
        assert!(e.decks[..3].iter().all(|d| d.playing));
        assert!(!e.decks[3].playing);
    });
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
