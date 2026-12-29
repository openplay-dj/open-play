use super::*;
use std::fs;

pub(super) fn label(output: &egui::FullOutput, name: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|item| match &item.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {name}"))
}

fn cap(output: &egui::FullOutput) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Rect(r)
                if r.rect.size() == vec2(23., 9.)
                    && r.rect.center().x > 1320.
                    && r.rect.center().y < 450. =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .expect("B tempo cap")
}

fn tap_at(app: &mut Studio, ctx: &Context, pos: Pos2, at: Instant) {
    for (pressed, event_at) in [(true, at), (false, at + Duration::from_millis(10))] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_at(ctx, event_at));
    }
}

#[test]
fn pitch_tap_and_held_roll_on_four_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-tempo-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let library = dir.join("state.json");
    let mut app = Studio::new(4, Some(library.clone()), false).unwrap();
    let paths = if let Some(paths) = std::env::var_os("OPEN_PLAY_TEST_TRACKS") {
        std::env::split_paths(&paths).take(4).collect()
    } else {
        (0..4)
            .map(|i| {
                let path = dir.join(format!("{i}.wav"));
                fs::write(&path, recovery::fixture_wav()).unwrap();
                path
            })
            .collect()
    };
    app.import(paths, true);
    let start = Instant::now();
    while app.busy() {
        app.tick();
        assert!(start.elapsed() < Duration::from_secs(120));
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(app.library.rows.len(), 4);
    // Controlled grid inputs isolate UI and transport from detector accuracy.
    for (d, bpm) in [132., 120., 110., 128.].into_iter().enumerate() {
        app.change_grid(
            d,
            studio::timing::Timing {
                fixed: Some(bpm),
                ..Default::default()
            },
        );
    }
    let ctx = Context::default();
    view::style(&ctx);
    let draw = |app: &mut Studio| frame(app, &ctx, vec![]);
    let rest = cap(&draw(&mut app));
    click(&mut app, &ctx, 101., 391.);
    click(&mut app, &ctx, 1324., 265.);
    let synced = draw(&mut app);
    let at = cap(&synced);
    assert!(at.y > rest.y + 10.);
    let dial = label(&synced, "+10.0%");
    assert!(
        app.audio
            .edit(|e| e.decks[1].synced && !e.decks[1].playing && e.decks[0].rate == 1.)
    );
    for _ in 0..2 {
        click(&mut app, &ctx, dial.x, dial.y);
        draw(&mut app);
    }
    let wide = cap(&draw(&mut app));
    assert!(wide.y > rest.y && wide.y < at.y);
    assert!(
        app.audio
            .edit(|e| e.decks[1].synced && (e.decks[1].rate - 1.1).abs() < 1e-8)
    );
    eprintln!("B cap center={} synced={} widened={}", rest.y, at.y, wide.y);
    // Release Sync, tap 120 audible BPM at +10%, then lock the grid.
    click(&mut app, &ctx, 1324., 265.);
    click(&mut app, &ctx, 1204., 265.);
    draw(&mut app);
    let tap = label(&draw(&mut app), "Tap BPM");
    frame(&mut app, &ctx, vec![Event::PointerMoved(tap)]);
    let tap = label(&draw(&mut app), "Tap BPM");
    let first = Instant::now();
    tap_at(&mut app, &ctx, tap, first);
    tap_at(&mut app, &ctx, tap, first + Duration::from_millis(500));
    assert_eq!(
        app.library.rows[1].timing.fixed,
        Some(109.09),
        "{}",
        app.message
    );
    recovery::click_label(&mut app, &ctx, "Lock beat grid");
    assert!(app.library.rows[1].grid_locked);
    app.undo_grid(1);
    assert_eq!(app.library.rows[1].timing.fixed, Some(109.09));
    app.editor = None;
    for i in 1..4 {
        app.audio.edit(|e| e.sync(i).unwrap());
        app.act(i, engine::Deck::toggle);
    }
    app.pads = Some(3);
    draw(&mut app);
    draw(&mut app);
    let pads = draw(&mut app);
    let initial = label(&pads, "1/2");
    let pads = frame(&mut app, &ctx, vec![Event::PointerMoved(initial)]);
    let half = label(&pads, "1/2");
    let quarter = label(&pads, "1/4");
    pointer(&mut app, &ctx, half.x, half.y, true);
    let render = |app: &Studio| {
        app.audio.edit(|e| {
            e.render(&mut vec![[0.; 2]; 13571], 48000);
            assert!(e.decks.iter().all(|d| d.playing));
            assert_eq!(e.master_deck, Some(0));
            assert!(e.decks[1..].iter().all(|d| d.synced));
            e.decks[3].roll_beats()
        })
    };
    assert_eq!(render(&app), Some(0.5), "{}", app.message);
    frame(&mut app, &ctx, vec![Event::PointerMoved(quarter)]);
    assert_eq!(render(&app), Some(0.25), "roll resize {}", app.message);
    pointer(&mut app, &ctx, 8., 8., false);
    assert_eq!(render(&app), None);
    let latest = label(&draw(&mut app), "1/2");
    frame(&mut app, &ctx, vec![Event::PointerMoved(latest)]);
    pointer(&mut app, &ctx, latest.x, latest.y, true);
    assert_eq!(
        render(&app),
        Some(0.5),
        "pad {half:?} now {latest:?} {}",
        app.message
    );
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    assert_eq!(render(&app), None);
    app.stop_all();
    drop(app);
    let saved = library::Library::open(Some(library)).unwrap();
    assert_eq!(saved.rows[1].timing.fixed, Some(109.09));
    assert!(saved.rows[1].grid_locked);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn performance_repeat_wraps_only_the_selected_deck_and_can_be_disabled() {
    let path = std::env::temp_dir().join(format!("openplay-repeat-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    let ctx = Context::default();
    app.pads = Some(2);
    recovery::click_label(&mut app, &ctx, "Repeat");
    app.audio.edit(|e| {
        for d in &mut e.decks {
            d.position = 79_990.;
            d.toggle();
        }
        e.render(&mut [[0.; 2]; 32], 8000);
        assert_eq!(
            e.decks.each_ref().map(|d| d.playing),
            [false, false, true, false]
        );
        assert_eq!(e.decks[2].position, 22.);
    });
    recovery::click_label(&mut app, &ctx, "Repeat");
    app.audio.edit(|e| {
        e.decks[2].position = 79_990.;
        e.render(&mut [[0.; 2]; 32], 8000);
        assert!(e.decks.iter().all(|d| !d.playing));
    });
    fs::remove_file(path).unwrap();
}

#[test]
fn sync_release_keeps_speed_and_isolates_manual_tempo_step() {
    let dir = std::env::temp_dir().join(format!("openplay-unlink-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    let paths = (0..4)
        .map(|i| {
            let path = dir.join(format!("{i}.wav"));
            fs::write(&path, recovery::fixture_wav()).unwrap();
            path
        })
        .collect();
    app.import(paths, true);
    recovery::settle(&mut app);
    fs::remove_dir_all(dir).unwrap();
    for (i, bpm) in [132., 120., 128., 125.].into_iter().enumerate() {
        app.change_grid(
            i,
            studio::timing::Timing {
                fixed: Some(bpm),
                ..Default::default()
            },
        );
    }
    app.audio.edit(|e| {
        e.decks[0].toggle();
        for i in 1..4 {
            e.sync(i).unwrap();
            e.decks[i].toggle();
        }
        e.render(&mut [[0.; 2]; 4096], 8000);
    });
    let ctx = Context::default();
    view::style(&ctx);
    let inspect = |app: &Studio, linked| {
        app.audio.edit(|e| {
            assert_eq!(e.master_deck, Some(0));
            assert!(e.decks.iter().all(|d| d.playing));
            assert_eq!(e.decks[1].synced, linked);
            assert!(e.decks[2..].iter().all(|d| d.synced));
            e.decks.each_ref().map(|d| (d.position, d.rate))
        })
    };
    // The muted mixer advances too. Compare source travel against A’s clock.
    let before = inspect(&app, true);
    assert!((before[1].1 - 1.1).abs() < 1e-8);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 1324., 265.);
    let released = inspect(&app, false);
    for i in 0..4 {
        assert_eq!(released[i].1, before[i].1);
        let travel = (released[0].0 - before[0].0) * before[i].1;
        assert!((released[i].0 - before[i].0 - travel).abs() < 1e-5);
    }
    let screen = frame(&mut app, &ctx, vec![]);
    let step = screen
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "+"
                    && t.pos.x > 1100.
                    && (300.0..430.0).contains(&t.pos.y) =>
            {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("B tempo increase");
    click(&mut app, &ctx, step.x, step.y);
    let after = inspect(&app, false);
    let elapsed = after[0].0 - released[0].0;
    for i in [0, 2, 3] {
        assert_eq!(after[i].1, before[i].1);
        assert!((after[i].0 - released[i].0 - elapsed * after[i].1).abs() < 1e-5);
    }
    let b = after[1].0 - released[1].0;
    assert!((elapsed * 1.1 - 1e-5..=elapsed * 1.101 + 1e-5).contains(&b));
    assert!((after[1].1 - 1.101).abs() < 1e-8);
    app.stop_all();
}
