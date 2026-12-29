use super::*;
use studio::timing::Timing;

#[test]
#[ignore = "four local tracks with detected grids, no output device"]
fn muted_sync_loop_and_master_jump() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .take(4)
        .collect();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(files, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.audible);
    assert!(app.loaded.iter().all(Option::is_some));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    // Insert a known local tempo change on A in the temporary session only.
    let marker = app.audio.edit(|e| {
        let deck = &e.decks[0];
        let g = deck.grid.as_ref().unwrap();
        g.frame_at(7.) / f64::from(deck.track.as_ref().unwrap().rate)
    });
    app.change_grid(0, Timing::default().with_marker(marker, 150.).unwrap());
    assert!(app.message.is_empty(), "{}", app.message);
    let bpms = app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            let frame = d.grid.as_ref().unwrap().frame_at(4.9);
            d.seek(frame / d.track.as_ref().unwrap().samples.len() as f64);
            if i == 1 || i == 3 {
                d.quantize = true;
                d.set_loop_beats(4).unwrap();
                d.toggle_loop().unwrap();
                assert!(d.position < d.loop_range().unwrap().0);
            }
            if i != 3 {
                d.toggle();
            }
        }
        let start = e.decks.each_ref().map(|d| d.position);
        for i in 1..4 {
            e.sync(i).unwrap();
        }
        e.decks[3].toggle();
        e.transport_changed();
        assert_eq!(start, e.decks.each_ref().map(|d| d.position));
        e.render(&mut [[0.; 2]; 4096], 48000);
        for i in [1, 3] {
            assert!(e.decks[i].position > e.decks[i].loop_range().unwrap().0);
        }
        e.decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().local_bpm(d.position))
    });
    app.jump(0, 4);
    assert!(app.message.is_empty(), "{}", app.message);
    app.audio.edit(|e| {
        let mut out = [[0.; 2]; 1024];
        e.render(&mut out, 48000);
        assert!(out.iter().flatten().all(|s| s.is_finite()));
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        let rates = e.decks.each_ref().map(|d| d.rate);
        println!("Detected BPM {bpms:?}, after jump rates {rates:?}, beats {beats:?}");
        assert!((rates[0] * 150. - bpms[0]).abs() < 1e-5);
        for i in 1..4 {
            assert!(e.decks[i].playing && e.decks[i].synced);
            assert!((rates[i] * bpms[i] - bpms[0]).abs() < 1e-5);
            assert!((beats[0] - beats[i] - 4.).abs() < 1e-5);
        }
    });
    app.stop_all();
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
}

#[test]
#[ignore = "four local tracks with detected grids, no output device"]
fn muted_sync_bar_launch_and_short_loop() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .take(4)
        .collect();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(files, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.loaded.iter().all(Option::is_some));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    let ctx = Context::default();
    view::style(&ctx);
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "Align Sync to bars");
    let start = app.audio.edit(|e| {
        assert!(e.bar_sync);
        for (i, d) in e.decks.iter_mut().enumerate() {
            let frame = d.grid.as_ref().unwrap().frame_at(32.25 + i as f64);
            d.seek(frame / d.track.as_ref().unwrap().samples.len() as f64);
            if i == 3 {
                d.set_loop_beats(2).unwrap();
                d.toggle_loop().unwrap();
            }
            if i != 2 {
                d.toggle();
            }
        }
        e.decks.each_ref().map(|d| d.position)
    });
    // Press Sync on the outgoing deck first, then join C and D.
    for i in [0, 2, 3] {
        app.sync_deck(i).unwrap();
    }
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert_eq!(e.decks[0].rate, 1.);
        assert_eq!(e.decks[0].position, start[0]);
        assert_eq!(e.decks[2].position, start[2]);
        assert_eq!(e.decks[3].position, start[3]);
        e.decks[2].toggle();
        e.render(&mut [[0.; 2]; 4096], 48000);
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        let bpms = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().local_bpm(d.position) * d.rate);
        println!("Bar Sync effective BPM {bpms:?}, grid beats {beats:?}");
        for i in 1..4 {
            assert!((bpms[i] - bpms[0]).abs() < 1e-4);
            let bars = (beats[i] - beats[0]) / 4.;
            assert_eq!((bars - bars.round()).abs() < 1e-5, i != 3);
        }
    });
    let screen = frame(&mut app, &ctx, vec![]);
    let count = |label| {
        screen
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label))
            .count()
    };
    assert_eq!(count("Synced"), 2);
    assert!(count("Tempo") >= 1);
    app.stop_all();
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
}
