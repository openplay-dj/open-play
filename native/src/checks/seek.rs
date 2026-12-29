use super::*;

#[test]
fn preview_hold_and_release_do_not_repeat_a_seek() {
    let path = std::env::temp_dir().join(format!("openplay-seek-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone()], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let position = |app: &Studio| app.audio.edit(|e| e.decks[0].position);
    app.act(0, engine::Deck::toggle);
    pointer(&mut app, &ctx, 282., 310., true);
    let start = position(&app);
    assert!((38000. ..42000.).contains(&start), "{start}");
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 1000], 8000));
    frame(&mut app, &ctx, vec![]);
    let held = position(&app);
    pointer(&mut app, &ctx, 282., 310., false);
    let released = position(&app);
    app.stop_all();
    assert!(
        held >= start + 999. && released >= held,
        "{start} → {held} → {released}"
    );
}

fn shift_click(app: &mut Studio, ctx: &Context, pos: Pos2) {
    let modifiers = egui::Modifiers::SHIFT;
    for pressed in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    }
}

#[test]
#[ignore = "requires four local OPEN_PLAY_TEST_TRACKS with compatible grids"]
fn local_needle_lock_and_phase_recovery() {
    let (mut app, ctx) = local_decks();
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "Protect playing decks from seeks");
    assert!(app.library.protect_seek);
    click(&mut app, &ctx, 2., 2.);
    let at = |app: &Studio| app.audio.edit(|e| e.decks[3].fraction());
    click(&mut app, &ctx, 1078., 502.);
    assert!((0.49..0.51).contains(&at(&app)), "Paused seek {}", at(&app));
    start_linked(&mut app, &ctx);
    click(&mut app, &ctx, 900., 502.);
    assert!(app.message.contains("protected") && at(&app) > 0.51);
    // Aim a quarter beat late. Compute the pixel from the current real grids
    // rather than depending on a particular filename, BPM or starting phase.
    let x = app.audio.edit(|e| {
        let a = &e.decks[0];
        let d = &e.decks[3];
        let grid = d.grid.as_ref().unwrap();
        let start = grid.beat_at(d.position * 0.5).floor();
        let phase = a.grid.as_ref().unwrap().beat_at(a.position).rem_euclid(1.);
        let frac =
            grid.frame_at(start + phase - 0.25) / d.track.as_ref().unwrap().samples.len() as f64;
        806. + 544. * frac as f32
    });
    shift_click(&mut app, &ctx, pos2(x, 502.));
    assert!((0.23..0.29).contains(&at(&app)), "Shift seek {}", at(&app));
    let offset = |app: &Studio| {
        app.audio.edit(|e| {
            let beats = e
                .decks
                .each_ref()
                .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
            beats.map(|b| b - beats[0] - (b - beats[0]).round())
        })
    };
    let manual = offset(&app);
    let tempo = text_position(&mut app, &ctx, "Tempo");
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 2048], 48000));
    let later = offset(&app);
    println!("Shift seek phase in beats {manual:?} then {later:?}");
    assert!(manual[1..3].iter().all(|b| b.abs() < 0.0001));
    assert!(manual[3].abs() > 0.01 && (manual[3] - later[3]).abs() < 0.0001);
    shift_click(&mut app, &ctx, tempo);
    assert_group(&app);
    app.stop_all();
}

fn local_decks() -> (Studio, Context) {
    let tracks = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert!(tracks.len() >= 4);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(tracks[..4].to_vec(), true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    let ctx = Context::default();
    view::style(&ctx);
    (app, ctx)
}

fn start_linked(app: &mut Studio, ctx: &Context) {
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            d.seek(0.28 + i as f64 * 0.08);
        }
    });
    for (x, y) in [
        (101., 391.),
        (897., 391.),
        (101., 579.),
        (897., 579.),
        (1324., 265.),
        (521., 455.),
        (1324., 455.),
    ] {
        click(app, ctx, x, y);
    }
    assert_group(app);
}

#[test]
#[ignore = "requires five local OPEN_PLAY_TEST_TRACKS with the first four sync-compatible"]
fn local_handoff_during_cold_replacement() {
    let (mut app, ctx) = local_decks();
    let next = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .nth(4)
        .unwrap();
    frame(&mut app, &ctx, vec![]);
    start_linked(&mut app, &ctx);
    let status = |app: &Studio| {
        app.audio.edit(|e| {
            let bpm = e
                .decks
                .each_ref()
                .map(|d| d.grid.as_ref().map(|g| g.local_bpm(d.position) * d.rate));
            (e.master_deck, bpm, e.decks.each_ref().map(|d| d.position))
        })
    };
    let initial = status(&app);
    click(&mut app, &ctx, 1266., 455.); // D takes Master
    assert_eq!(status(&app).0, Some(3));
    click(&mut app, &ctx, 1193., 562.); // D tempo +
    let (_, linked, start) = status(&app);
    let tempo = linked[3].unwrap();
    assert!(tempo > initial.1[0].unwrap());
    assert!(linked.iter().all(|v| (v.unwrap() - tempo).abs() < 1e-6));
    click(&mut app, &ctx, 897., 579.); // Pause D
    assert_eq!(status(&app).0, Some(0));
    app.import(vec![next.clone()], false);
    app.load_from_library(app.library.index(&next).unwrap(), 3);
    assert!(app.pending[3].is_some());
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut frames = 0;
    while app.busy() {
        frame(&mut app, &ctx, vec![]);
        let (master, rates, _) = status(&app);
        assert_eq!(master, Some(0));
        assert!(rates[..3].iter().all(|v| (v.unwrap() - tempo).abs() < 1e-6));
        assert!(Instant::now() < deadline);
        frames += 1;
        std::thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(app.loaded[3], Some(next));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    app.audio.edit(|e| {
        assert!(!e.decks[3].playing && !e.decks[3].synced);
        for (i, d) in e.decks[..3].iter().enumerate() {
            assert!(d.playing && d.position > start[i]);
        }
    });
    println!(
        "Master A → D → A, {:.3} → {tempo:.3} BPM, {frames} frames during cold replacement",
        initial.1[0].unwrap()
    );
    app.stop_all();
}
