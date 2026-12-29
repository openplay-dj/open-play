use super::{Context, Duration, Instant, Studio, click, egui, frame, view};
use std::{sync::Arc, thread::sleep};

#[test]
#[ignore = "requires OPEN_PLAY_TEST_TRACKS with four distinct, sync-compatible local files"]
fn muted_four_deck_replacement() {
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(180);
    app.import(paths, true);
    while app.busy() {
        assert!(Instant::now() < deadline, "Initial load timed out");
        app.tick();
        sleep(Duration::from_millis(5));
    }
    assert_eq!(app.library.rows.len(), 4);
    assert!(app.loaded.iter().all(Option::is_some) && !app.audible);
    app.audio.edit(|e| {
        for (i, deck) in e.decks.iter_mut().enumerate() {
            deck.seek(0.28 + i as f64 * 0.08);
        }
    });
    let ctx = Context::default();
    view::style(&ctx);
    app.zoom = 16.;
    frame(&mut app, &ctx, vec![]);
    // Start A–D and link B and C to A using the four-deck controls.
    for (x, y) in [
        (101., 391.),
        (897., 391.),
        (101., 579.),
        (897., 579.),
        (1324., 265.),
        (521., 455.),
    ] {
        click(&mut app, &ctx, x, y);
    }
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| d.playing)));
    click(&mut app, &ctx, 897., 579.);
    // The optional phase display reads this group without changing it.
    click(&mut app, &ctx, 451., 22.);
    assert!(app.phase);
    let output = frame(&mut app, &ctx, vec![]);
    let labels = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(labels.contains(&"Paused"));
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("Master  ") || *l == "Weak grid")
    );
    let offsets = labels
        .iter()
        .filter(|l| l.starts_with("0 ms") || **l == "Weak grid" || **l == "Weak master grid")
        .count();
    assert!(offsets >= 2);
    println!(
        "Phase strip: {offsets} aligned or explicitly uncertain, {} estimates at 0 ms",
        labels.iter().filter(|l| l.starts_with("0 ms")).count()
    );
    click(&mut app, &ctx, 451., 22.);
    assert!(!app.phase);
    frame(&mut app, &ctx, vec![]);
    // Weak handles leave disposal of D's old PCM inside the measured path.
    let original = app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| Arc::downgrade(d.track.as_ref().unwrap()))
    });
    let sample = |app: &Studio| {
        let (valid, positions, beats) = app.audio.edit(|e| {
            let valid = e.master_deck == Some(0)
                && e.decks[1].synced
                && e.decks[2].synced
                && !e.decks[3].playing
                && e.decks[..3].iter().zip(&original).all(|(deck, old)| {
                    deck.playing
                        && deck
                            .track
                            .as_ref()
                            .is_some_and(|t| Arc::as_ptr(t) == old.as_ptr())
                });
            let beats = [0, 1, 2].map(|i| {
                let deck = &e.decks[i];
                deck.grid
                    .as_ref()
                    .map_or(f64::NAN, |g| g.beat_at(deck.position))
            });
            (valid, [0, 1, 2].map(|i| e.decks[i].position), beats)
        });
        assert!(
            valid,
            "Playback, track ownership or Sync changed during replacement"
        );
        (positions, [beats[1] - beats[0], beats[2] - beats[0]])
    };
    let switch = std::env::var_os("OPEN_PLAY_SWITCH_LANES").is_some();
    let crate_switch = std::env::var_os("OPEN_PLAY_SWITCH_CRATE").is_some();
    assert!(
        !(switch && crate_switch),
        "Choose one action during the load"
    );
    let target = if crate_switch {
        let set = app.library.create_crate("Incoming").unwrap();
        app.library.append_tracks(set, vec![1, 0]).unwrap();
        app.mark_dirty();
        app.search = "this-filter-hides-the-incoming-set".into();
        super::text_position(&mut app, &ctx, "No matching tracks");
        Some(super::text_position(&mut app, &ctx, "Incoming"))
    } else {
        switch.then(|| egui::pos2(288., 22.))
    };
    let (start, offsets) = sample(&app);
    assert!(offsets.iter().all(|n| (n - n.round()).abs() < 1e-4));
    app.request(0, 3);
    assert_eq!(app.pending[3], Some(0));
    let began = Instant::now();
    let mut times = Vec::new();
    let mut worst = Duration::ZERO;
    let mut stages = Default::default();
    let mut previous = start;
    while app.busy() {
        let n = times.len();
        let events = if let Some(pos) = target.filter(|_| n < 2) {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: n == 0,
                    modifiers: Default::default(),
                },
            ]
        } else {
            vec![]
        };
        super::cost::take();
        let cpu = super::cost::cpu_time();
        let now = Instant::now();
        let output = frame(&mut app, &ctx, events);
        let ui = now.elapsed();
        if crate_switch && n == 1 {
            assert_eq!(app.pending[3], Some(0), "D finished before crate switch");
            assert!(app.search.is_empty());
            let previews = output
                .shapes
                .iter()
                .filter(|s| {
                    s.clip_rect.size() == egui::vec2(190., 24.)
                        && matches!(&s.shape, egui::Shape::Mesh(mesh) if !mesh.vertices.is_empty())
                })
                .count();
            assert!(previews >= 2, "missing crate previews");
        }
        let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
        let total = now.elapsed();
        times.push(total);
        if crate_switch && n == 1 {
            println!("Opened crate and restored previews during D decode: {total:?}");
        }
        if switch && n == 1 {
            assert_eq!(app.pending[3], Some(0), "D finished before the lane switch");
            assert!(app.library.vertical_waves);
            println!("Horizontal to vertical during D decode: {total:?}");
        }
        if total > worst {
            worst = total;
            let used = cpu
                .zip(super::cost::cpu_time())
                .map(|(start, end)| end.saturating_sub(start));
            stages = (super::cost::take(), ui, total - ui, used);
        }
        assert!(!mesh.is_empty());
        assert!(
            began.elapsed() < Duration::from_secs(90),
            "Replacement timed out"
        );
        let (positions, current) = sample(&app);
        assert!(positions.iter().zip(previous).all(|(p, old)| *p >= old));
        assert!(
            current
                .iter()
                .zip(offsets)
                .all(|(n, old)| (n - old).abs() < 1e-4)
        );
        previous = positions;
        if app.busy() {
            sleep(Duration::from_millis(16).saturating_sub(now.elapsed()));
        }
    }
    assert!(previous.iter().zip(start).all(|(p, old)| *p > old));
    assert!(app.loaded[3] == app.loaded[0] && app.pending[3].is_none());
    let disposal = Instant::now();
    while original[3].strong_count() != 0 && disposal.elapsed() < Duration::from_secs(2) {
        sleep(Duration::from_millis(1));
    }
    assert!(original[3].upgrade().is_none());
    println!(
        "Handoff frame including UI mesh {:?}",
        times.last().unwrap()
    );
    assert!(
        app.audio
            .edit(|e| e.decks[3].track.is_some() && e.decks[3].position == 0.)
    );
    println!(
        "Slowest frame wall times (lock wait can overlap load), UI total, tessellation, thread CPU: {stages:?}"
    );
    times.sort_unstable();
    let n = times.len();
    assert!(n >= 2);
    let median = (times[(n - 1) / 2] + times[n / 2]) / 2;
    println!(
        "Muted D replacement at 16s, {n} offscreen draw + tessellate frames: median {median:?}, p95 {:?}, worst {:?}",
        times[(95 * n).div_ceil(100) - 1],
        times[n - 1]
    );
}
