use super::*;
use studio::timing::Timing;

#[test]
fn base_correction_is_explicit_and_protects_the_loop_on_another_deck() {
    let source = std::env::temp_dir().join(format!("openplay-octave-{}.wav", std::process::id()));
    fs::write(&source, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(source).unwrap();

    let original = Timing {
        fixed: Some(120.),
        shift: 0.01,
        ..Default::default()
    }
    .with_marker(9.01, 90.)
    .unwrap();
    app.change_grid(0, original.clone());
    app.audio.edit(|e| {
        e.decks[3].seek(0.95);
        e.decks[1].seek(0.766);
        e.decks[1].quantize = false;
    });
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, label| click_label(app, &ctx, label);
    app.editor = Some((3, 90.));
    click(&mut app, "½ BPM");
    assert_eq!(app.library.rows[0].timing, original);
    click(&mut app, "Cancel");
    assert_eq!(app.library.rows[0].timing, original);
    click(&mut app, "½ BPM");
    click(&mut app, "Apply 60.00 BPM");
    let corrected = app.library.rows[0].timing.clone();
    assert_eq!(corrected.fixed, Some(60.));
    assert_eq!(corrected.markers, original.markers);
    app.audio.edit(|e| {
        for d in &e.decks {
            let g = d.grid.as_ref().unwrap();
            assert!(g.beat_at(80.).abs() < 1e-8);
            assert!((g.beat_at(9.51 * 8000.) - 9.75).abs() < 1e-8);
            assert_eq!(g.local_bpm(9.51 * 8000.), 90.);
        }
    });
    click(&mut app, "×2 BPM");
    click(&mut app, "Apply 120.00 BPM");
    assert_eq!(app.library.rows[0].timing, original);
    app.set_grid_lock(0, true);
    click(&mut app, "½ BPM");
    assert_eq!(app.library.rows[0].timing, original);
    app.set_grid_lock(0, false);
    click(&mut app, "Undo last edit");
    assert_eq!(app.library.rows[0].timing, corrected);

    app.change_grid(
        0,
        Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.edit_loop(1, |deck| deck.auto_pad(4.));
    let before = app.library.rows[0].clone();
    click(&mut app, "½ BPM");
    click(&mut app, "Apply 60.00 BPM");
    assert!(app.message.contains("loop"), "{}", app.message);
    assert_eq!(app.library.rows[0].timing, before.timing);
    assert_eq!(app.library.rows[0].previous_timing, before.previous_timing);
    assert_eq!(
        app.audio.edit(|e| e.decks[1].loop_range()),
        Some((61280., 77280.))
    );
    assert!(!app.audible);
}

#[test]
fn detected_grid_correction_survives_reload_without_flattening_timing() {
    let dir = std::env::temp_dir().join(format!("openplay-scale-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let path = dir.join("track.wav");
    fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    let bpm = app.library.rows[0].base_bpm().unwrap();
    let edit = app.library.rows[0]
        .timing
        .scale_base(Some(bpm), false)
        .unwrap();
    app.adjust_grid(0, edit);
    assert_eq!(app.library.rows[0].base_bpm(), Some(bpm / 2.));
    drop(app);
    let mut app = Studio::new(4, Some(state), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.library.rows[0].base_bpm(), Some(bpm / 2.));
    app.audio.edit(|e| {
        for d in &e.decks {
            let raw = d.track.as_ref().unwrap().grid.as_ref().unwrap();
            let grid = d.grid.as_ref().unwrap();
            assert!(!d.playing);
            for at in [0., 18456., 74421.] {
                assert!((grid.beat_at(at) * 2. - raw.beat_at(at)).abs() < 1e-8);
            }
        }
    });
    app.undo_grid(3);
    assert_eq!(app.library.rows[0].base_bpm(), Some(bpm));
    assert!(!app.audible);
    drop(app);
    assert_eq!(fs::read(path).unwrap(), fixture_wav());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "four distinct local tracks with detected grids, no output device"]
fn muted_detected_scale_with_drift_sections() {
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths, true);
    let until = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.library.rows.len(), 4);
    assert!(!app.audible && app.library.rows.iter().all(|r| !r.overview.is_empty()));
    let mut total_sections = 0;
    for d in 0..4 {
        let row = app.timing_row(d).unwrap();
        let base = app.library.rows[row].base_bpm().unwrap();
        let other = d ^ 1;
        app.act(other, engine::Deck::toggle);
        let before = app.library.rows[row].timing.clone();
        let next = before.scale_base(Some(base), false).unwrap();
        app.adjust_grid(d, next);
        assert_eq!(app.library.rows[row].base_bpm(), Some(base / 2.));
        app.audio.edit(|e| {
            let deck = &e.decks[d];
            let track = deck.track.as_ref().unwrap();
            let raw = track.grid.as_ref().unwrap();
            let scaled = deck.grid.as_ref().unwrap();
            let sections = raw.draft_sections();
            for &(seconds, _) in &sections {
                let frame = seconds * f64::from(track.rate);
                assert!((scaled.beat_at(frame) * 2. - raw.beat_at(frame)).abs() < 1e-8);
                assert!((scaled.local_bpm(frame) * 2. - raw.local_bpm(frame)).abs() < 1e-8);
            }
            total_sections += sections.len();
            println!(
                "Deck {d} · {base:.3} → {:.3} BPM · {} sections",
                scaled.bpm,
                sections.len()
            );
            assert!(e.decks[other].playing && e.decks[other].rate == 1.);
            assert_eq!(e.decks[d].rate, 1.);
            e.render(&mut [[0.; 2]; 1024], 48000);
            assert!(e.decks[other].position > 0.);
        });
        app.undo_grid(d);
        assert_eq!(app.library.rows[row].timing, before);
        app.act(other, engine::Deck::stop);
    }
    assert!(total_sections > 4);
    app.stop_all();
}
