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
