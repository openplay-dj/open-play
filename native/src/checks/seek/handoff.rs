use super::*;

#[test]
#[ignore = "requires five distinct local OPEN_PLAY_TEST_TRACKS with usable grids"]
fn local_autoplay_master_handoff() {
    let (mut app, ctx) = local_decks();
    let next = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .nth(4)
        .unwrap();
    let row = app.library.add(next.clone());
    assert_eq!(row, 4);
    assert!(app.library.add_to_prepare(row));
    app.zoom = 16.;
    recovery::click_label(&mut app, &ctx, "Library ▾");
    recovery::click_label(&mut app, &ctx, "Maintain Sync on track load");
    assert!(app.library.maintain_sync_on_load);
    recovery::click_label(&mut app, &ctx, "Prepare");
    recovery::click_label(&mut app, &ctx, "Autoplay off");
    start_linked(&mut app, &ctx);
    click(&mut app, &ctx, 1266., 455.);
    // Seek within the last render block. The mixer must report the end itself.
    let (master, bpm, start) = app.audio.edit(|e| {
        let d = &mut e.decks[3];
        d.seek(1. - 64. / d.track.as_ref().unwrap().samples.len() as f64);
        let bpm = d.grid.as_ref().unwrap().local_bpm(d.position) * d.rate;
        e.transport_changed();
        (e.master_deck, bpm, e.decks.each_ref().map(|d| d.position))
    });
    assert_eq!(master, Some(3));
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut frames = 0;
    let mut worst = Duration::ZERO;
    let mut stages = cost::Cost::default();
    let mut max_error = 0_f64;
    let mut seen_loading = false;
    loop {
        cost::take();
        let now = Instant::now();
        let output = frame(&mut app, &ctx, vec![]);
        let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
        let elapsed = now.elapsed();
        if elapsed > worst {
            worst = elapsed;
            stages = cost::take();
        }
        frames += 1;
        assert!(!mesh.is_empty());
        seen_loading |= app.autoplay_pending(3) == Some(row);
        let finished = app.loaded[3].as_ref() == Some(&next);
        let (master, state) = app.audio.edit(|e| {
            (
                e.master_deck,
                e.decks.each_ref().map(|d| {
                    let g = d.grid.as_ref().unwrap();
                    (
                        d.playing,
                        d.synced,
                        d.position,
                        g.beat_at(d.position),
                        g.local_bpm(d.position) * d.rate,
                    )
                }),
            )
        });
        if master != Some(3) {
            assert_eq!(master, Some(0));
            for (i, &(playing, linked, pos, beat, tempo)) in
                state.iter().enumerate().take(if finished { 4 } else { 3 })
            {
                assert!(playing && (i == 0 || linked));
                assert!((tempo - bpm).abs() < 1e-4);
                let offset = beat - state[0].3;
                max_error = max_error.max((offset - offset.round()).abs());
                if finished && i < 3 {
                    assert!(pos > start[i]);
                }
            }
        }
        if finished {
            break;
        }
        assert!(Instant::now() < deadline, "{}", app.message);
        std::thread::sleep(Duration::from_millis(16).saturating_sub(elapsed));
    }
    app.stop_all();
    assert!(seen_loading && max_error < 1e-4 && !app.audible);
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    assert_eq!(app.library.rows[row].plays, 1);
    println!(
        "D → A with Autoplay D, {bpm:.6} BPM, largest phase error {max_error:.9} beats, {frames} frames, slowest draw and tessellation {worst:?} {stages:?}"
    );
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
        app.audio.inspect(|e| {
            let bpm = e
                .decks
                .each_ref()
                .map(|d| d.grid.as_ref().map(|g| g.local_bpm(d.position) * d.rate));
            let beats = e
                .decks
                .each_ref()
                .map(|d| d.grid.as_ref().map(|g| g.beat_at(d.position)));
            let offset = beats[..3]
                .iter()
                .map(|beat| {
                    let delta = beat.unwrap() - beats[0].unwrap();
                    (delta - delta.round()).abs()
                })
                .fold(0., f64::max);
            (
                e.master_deck,
                bpm,
                e.decks.each_ref().map(|d| d.position),
                offset,
            )
        })
    };
    let initial = status(&app);
    click(&mut app, &ctx, 1266., 455.); // D takes Master
    assert_eq!(status(&app).0, Some(3));
    click(&mut app, &ctx, 1193., 562.); // D tempo +
    let (_, linked, start, mut max_error) = status(&app);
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
    let mut worst = Duration::ZERO;
    let mut worst_cpu = None;
    let mut stages = cost::Cost::default();
    let mut max_wait = Duration::ZERO;
    let mut deferred = 0;
    while app.busy() {
        cost::take();
        let cpu = cost::cpu_time();
        let now = Instant::now();
        let hover = Event::PointerMoved(pos2(100. + (frames % 100) as f32 * 10., 115.));
        let output = frame(&mut app, &ctx, vec![hover]);
        let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
        let elapsed = now.elapsed();
        let sample = cost::take();
        if elapsed > worst {
            worst = elapsed;
            worst_cpu = cpu
                .zip(cost::cpu_time())
                .map(|(start, end)| end.saturating_sub(start));
            stages = sample;
        }
        deferred += sample.deferred;
        max_wait = max_wait.max(sample.lock_wait);
        assert!(!mesh.is_empty());
        let (master, rates, _, residual) = status(&app);
        max_error = max_error.max(residual);
        assert_eq!(master, Some(0));
        assert!(rates[..3].iter().all(|v| (v.unwrap() - tempo).abs() < 1e-6));
        assert!(Instant::now() < deadline);
        frames += 1;
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(max_error < 0.0001, "Grid phase error {max_error} beats");
    assert_eq!(app.loaded[3], Some(next));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    app.audio.edit(|e| {
        assert!(!e.decks[3].playing && !e.decks[3].synced);
        for (i, d) in e.decks[..3].iter().enumerate() {
            assert!(d.playing && d.position > start[i]);
        }
    });
    println!(
        "Master A → D → A, {:.3} → {tempo:.3} BPM, {frames} hover frames during cold replacement, max grid error {max_error:.9} beats",
        initial.1[0].unwrap()
    );
    println!(
        "Peak draw + tessellation {worst:?}, CPU {worst_cpu:?}, {stages:?}, maximum lock wait per frame {max_wait:?}, deferred {deferred}"
    );
    app.stop_all();
}
