mod handoff;
use super::*;
use egui::{Key, Modifiers};

fn seek_key(app: &mut Studio, ctx: &Context, key: Key, modifiers: Modifiers, hold: bool) {
    for &(pressed, repeat) in &[(true, false), (true, true), (false, false)] {
        if repeat && !hold {
            continue;
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    }
}

#[test]
fn overview_keyboard_tracks_focus_protection_and_replacement() {
    let dir = std::env::temp_dir().join(format!("openplay-seek-keys-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let paths = ["first", "next"].map(|s| dir.join(format!("{s}.wav")));
    for file in &paths {
        std::fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(paths.to_vec(), true);
    recovery::settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let at = |app: &Studio| app.audio.edit(|e| e.decks[0].position);
    let key = |app: &mut Studio, k, m| seek_key(app, &ctx, k, m, false);
    click(&mut app, &ctx, 282., 310.);
    let start = at(&app);
    assert!((38000. ..42000.).contains(&start));
    seek_key(&mut app, &ctx, Key::ArrowRight, Modifiers::NONE, true);
    assert!((at(&app) - start - 16000.).abs() < 1e-5);
    key(&mut app, Key::ArrowLeft, Modifiers::NONE);
    assert!((at(&app) - start - 8000.).abs() < 1e-5);
    key(&mut app, Key::End, Modifiers::NONE);
    assert_eq!(at(&app), 80000.);
    key(&mut app, Key::Home, Modifiers::NONE);
    assert_eq!(at(&app), 0.);
    for modifiers in [Modifiers::COMMAND, Modifiers::CTRL, Modifiers::ALT] {
        key(&mut app, Key::ArrowRight, modifiers);
        assert_eq!(at(&app), 0.);
    }
    app.library.protect_seek = true;
    click(&mut app, &ctx, 282., 310.);
    // Muted playback still advances. Use B at the same rate as a reference.
    let gap = |app: &Studio| {
        app.audio
            .edit(|e| e.decks[0].position - e.decks[1].position)
    };
    app.audio.edit(|e| {
        e.decks[0].toggle();
        e.decks[1].toggle();
    });
    key(&mut app, Key::ArrowLeft, Modifiers::NONE);
    assert!(app.message.contains("protected") && (gap(&app) - start).abs() < 1e-5);
    key(&mut app, Key::ArrowRight, Modifiers::SHIFT);
    assert!((gap(&app) - start - 8000.).abs() < 1e-5);
    assert!(app.audio.edit(|e| e.decks[0].playing && e.decks[1].playing));
    app.act(0, engine::Deck::toggle);
    app.act(1, engine::Deck::toggle);
    let paused = at(&app);
    frame(&mut app, &ctx, vec![Event::WindowFocused(false)]);
    key(&mut app, Key::Home, Modifiers::NONE);
    assert_eq!(at(&app), paused);

    click(&mut app, &ctx, 282., 310.);
    app.request(1, 0);
    recovery::settle(&mut app);
    key(&mut app, Key::ArrowRight, Modifiers::NONE);
    assert_eq!(app.loaded[0], Some(paths[1].clone()));
    assert_eq!(at(&app), 0.);
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}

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
    let relative = |app: &Studio, step: f64| {
        app.audio.edit(|e| {
            let a = &e.decks[0];
            let d = &e.decks[3];
            let target = d.position + step * d.track.as_ref().unwrap().rate as f64;
            d.grid.as_ref().unwrap().beat_at(target) - a.grid.as_ref().unwrap().beat_at(a.position)
        })
    };
    for (key, step) in [(Key::ArrowRight, 1.), (Key::ArrowLeft, -1.)] {
        let expected = relative(&app, step);
        seek_key(&mut app, &ctx, key, Modifiers::SHIFT, false);
        assert!((relative(&app, 0.) - expected).abs() < 0.0001);
    }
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
