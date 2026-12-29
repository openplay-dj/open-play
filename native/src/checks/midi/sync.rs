use super::*;

#[test]
fn sync_button_keeps_outgoing_tempo_and_routes_to_its_partner() {
    let source =
        std::env::temp_dir().join(format!("openplay-sync-button-{}.wav", std::process::id()));
    std::fs::write(&source, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    recovery::settle(&mut app);
    std::fs::remove_file(source).unwrap();
    app.audio.edit(|e| {
        for (deck, bpm) in e.decks.iter_mut().zip([132., 120., 100., 125.]) {
            deck.grid = grid::Grid::fixed(bpm, 0., 8000).map(std::sync::Arc::new);
        }
        e.decks[0].toggle();
        e.decks[0].seek(0.13);
        e.decks[1].toggle();
    });
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    let press = |app: &mut Studio, send: &mut dyn FnMut(&[u8]) -> bool| {
        assert!(send(&[0x91, 5, 127]));
        assert!(send(&[0x91, 5, 0]));
        app.poll_midi();
    };
    press(&mut app, &mut send);
    expect(&app, 1., 1.1);
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert_eq!(e.decks[0].position, 10400.);
        assert!(e.decks[1].synced && e.decks[1].playing);
        assert!((e.decks[1].position - 3440.).abs() < 1e-5);
    });
    app.release_sync(1).unwrap();
    assert!(app.midi.relative(1));
    // The pair is still present but a queued Load owns B in this MIDI batch.
    assert!(send(&[0x92, 13, 127]));
    press(&mut app, &mut send);
    assert!(app.midi.relative(1));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.synced)));
    press(&mut app, &mut send);
    assert!(!app.midi.relative(1));
    app.stop_all();

    // Click D's on-screen Sync with C paused and two unrelated tracks playing.
    app.audio.edit(|e| {
        e.decks.iter_mut().for_each(engine::Deck::stop);
        for d in [3, 0, 1] {
            e.decks[d].toggle();
        }
    });
    let ctx = Context::default();
    view::style(&ctx);
    recovery::click_label(&mut app, &ctx, "Sync");
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(3));
        assert_eq!(e.decks[3].rate, 1.);
        assert!(e.decks[2].synced && !e.decks[2].playing);
        assert_eq!(e.decks[2].rate, 1.25);
        assert!(!e.decks[0].synced && !e.decks[1].synced);
        e.decks[2].toggle();
        e.render(&mut [[0.; 2]; 512], 8000);
        let phase = |d: &engine::Deck| d.grid.as_ref().unwrap().beat_at(d.position);
        assert!((phase(&e.decks[2]) - phase(&e.decks[3])).abs() < 1e-6);
        // B joins before A. The unrelated deck order must not decide handoff.
        for i in [1, 0] {
            e.decks[i].pause();
            e.decks[i].toggle();
            e.sync(i).unwrap();
        }
        e.decks[3].pause();
        e.transport_changed();
        assert_eq!(e.master_deck, Some(2));
        e.decks[2].pause();
        e.transport_changed();
        assert_eq!(e.master_deck, Some(1));
    });
    assert!(!app.audible);
    app.stop_all();
}
