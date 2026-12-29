use super::*;
use studio::timing::Timing;

#[test]
fn reloop_remembers_the_resized_loop_after_a_shared_grid_edit_and_seek() {
    let source = std::env::temp_dir().join(format!("openplay-reloop-{}.wav", std::process::id()));
    fs::write(&source, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(source).unwrap();

    let fixed = |bpm| Timing {
        fixed: Some(bpm),
        ..Default::default()
    };
    app.change_grid(0, fixed(120.));
    app.edit_loop(1, |deck| deck.auto_pad(2.));
    app.edit_loop(1, engine::Deck::toggle_loop);
    app.edit_loop(2, |deck| deck.recall_loop(1., 3.));
    app.edit_loop(3, |deck| deck.auto_pad(4.));
    app.saved_loop(3, 0, false);
    assert_eq!(app.library.rows[0].loops[0], Some([0., 2.]));

    app.change_grid(0, fixed(60.));
    app.audio.edit(|e| {
        assert_eq!(e.decks[3].loop_range(), Some((0., 32000.)));
        for d in 1..4 {
            e.seek_preview(d, 0.6).unwrap();
            assert!(e.decks[d].loop_range().is_none());
        }
    });
    assert!(!app.can_reloop(0));
    app.saved_loop(3, 1, false);
    assert_eq!(app.library.rows[0].loops[1], Some([0., 4.]));
    assert_eq!(app.library.rows[0].loops[0], Some([0., 2.]));
    for d in 1..4 {
        app.reloop(d);
    }
    app.audio.edit(|e| {
        assert_eq!(e.decks[1].loop_range(), Some((0., 8000.)));
        assert_eq!(e.decks[2].loop_range(), Some((8000., 24000.)));
        assert_eq!(e.decks[3].loop_range(), Some((0., 32000.)));
        assert!(e.decks.iter().all(|deck| !deck.playing));
    });
    app.saved_loop(3, 0, false);
    assert_eq!(
        app.audio.edit(|e| e.decks[3].loop_range()),
        Some((0., 16000.))
    );
    assert!(!app.audible);
}
