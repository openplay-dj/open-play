use super::*;

#[test]
fn measured_gain_through_browser_mixer_and_reopen() {
    let (set, mut app) = Set::build("gain-ui");
    let ctx = Context::default();
    view::style(&ctx);
    for label in [
        "set-a",
        "Library ▾",
        "Analyze…",
        "BPM and beat grid",
        "Key",
        "Analyze",
    ] {
        click_label(&mut app, &ctx, label);
    }
    settle(&mut app);
    let row = &app.library.rows[0];
    assert!(row.level.unwrap().lufs.is_some());
    assert!(row.key.is_none() && row.bpm.is_none() && !row.overview.is_empty());
    assert!(app.library.rows[1].level.is_none());
    for d in 0..4 {
        app.request(0, d);
    }
    settle(&mut app);
    app.audio.edit(|engine| engine.decks[2].trim_db = -3.);
    assert_eq!(app.gain_info(3).unwrap().db, 0.);
    app.set_track_gain(0, -2.);
    click_label(&mut app, &ctx, "D  ▾");
    click_label(&mut app, &ctx, "Auto Gain · all decks");
    let base = app.gain_info(3).unwrap().base.unwrap();
    assert!(base > 0. && app.library.auto_gain.enabled);
    for d in 0..4 {
        assert_eq!(app.gain_info(d).unwrap().db, base);
    }
    app.set_track_gain(3, -4.);
    assert!((app.gain_info(1).unwrap().db + 4.).abs() < 1e-5);
    click_label(&mut app, &ctx, "Reset Auto");
    assert_eq!(app.gain_info(1).unwrap().db, base);
    app.audio
        .edit(|engine| assert_eq!(engine.decks[2].trim_db, -3.));
    // Keep the entire expanded mixer menu reachable at minimum window size.
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(970., 700.));
    let draw = |app: &mut Studio| {
        ctx.run(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    draw(&mut app);
    let output = draw(&mut app);
    for label in [
        "Track gain",
        "Reset Auto",
        "Auto Gain · all decks",
        "Channel filters",
        "Upfader curve",
    ] {
        let pos = super::super::tempo_controls::label(&output, label);
        assert!(
            screen.contains(pos),
            "{label} outside minimum window at {pos:?}"
        );
    }
    app.set_track_gain(1, -5.);
    drop(app);
    let mut app = set.open();
    app.request(0, 3);
    settle(&mut app);
    assert!((app.gain_info(3).unwrap().db + 5.).abs() < 1e-5);
    app.set_auto_gain(false, 92);
    assert_eq!(app.gain_info(3).unwrap().db, -2.);
    assert!(!app.audible);
    let mut data = serde_json::to_value(&app.library).unwrap();
    data["rows"][0]["gain"]["manual"] = 25.into();
    let bad = set.0.join("bad.json");
    fs::write(&bad, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(library::Library::open(Some(bad)).is_err());
}

#[test]
#[ignore = "uses four local tracks without opening an output device"]
fn muted_source_levels() {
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
    for d in 0..4 {
        let info = app.gain_info(d).unwrap();
        assert_eq!(info.db, 0.);
        assert!(!info.auto);
        assert!(
            !app.library.rows[app.timing_row(d).unwrap()]
                .overview
                .is_empty()
        );
    }
    app.set_auto_gain(true, 92);
    for d in 0..4 {
        let info = app.gain_info(d).unwrap();
        let peak_db = 20. * info.peak.unwrap().log10();
        let lufs = info.lufs.unwrap();
        println!(
            "Deck {d} · {lufs:.2} LUFS · {peak_db:.2} dBFS · {:+.2} dB",
            info.db
        );
        assert_eq!(info.db, info.base.unwrap());
        assert!(info.db <= 0. || peak_db + info.db <= -0.999);
    }
    app.set_track_gain(2, 0.);
    for d in [0, 1, 3] {
        let info = app.gain_info(d).unwrap();
        assert_eq!(info.db, info.base.unwrap());
    }
    app.set_auto_gain(false, 92);
    for d in 0..4 {
        assert_eq!(app.gain_info(d).unwrap().db, 0.);
    }
}
