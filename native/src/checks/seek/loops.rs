use super::*;

#[test]
#[ignore = "requires four local OPEN_PLAY_TEST_TRACKS with compatible grids"]
fn local_save_trim_recall_d_preserves_the_other_three() {
    let (mut app, ctx) = local_decks();
    frame(&mut app, &ctx, vec![]);
    start_linked(&mut app, &ctx);
    let initial = app
        .audio
        .inspect(|e| e.decks.each_ref().map(|d| d.position));
    app.edit_loop(3, |deck| deck.auto_pad(4.));
    app.pads = Some(3);
    let hit = |app: &mut Studio, name| recovery::click_label(app, &ctx, name);
    hit(&mut app, "Save L1");
    let row = app.timing_row(3).unwrap();
    let [start, end] = app.library.rows[row].loops[0].unwrap();
    assert_group(&app);
    let out = frame(&mut app, &ctx, vec![]);
    let trim_out = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "+10" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap();
    click(&mut app, &ctx, trim_out.x, trim_out.y);
    hit(&mut app, "Save L1");
    let saved = app.library.rows[row].loops[0].unwrap();
    assert_eq!(saved[0], start);
    assert!((saved[1] - end - 0.01).abs() < 1e-8, "{saved:?} vs {end}");
    hit(&mut app, "Exit loop");
    assert!(app.audio.inspect(|e| e.decks[3].loop_range().is_none()));
    hit(&mut app, "L1");
    app.audio.inspect(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks.iter().all(|d| d.playing));
        let d = &e.decks[3];
        let rate = f64::from(d.track.as_ref().unwrap().rate);
        let (a, b) = d.loop_range().unwrap();
        assert!(!d.synced && d.manual_loop());
        assert!((a / rate - start).abs() < 1e-8 && (b / rate - saved[1]).abs() < 1e-8);
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        for i in 0..3 {
            let diff = beats[i] - beats[0];
            assert!((diff - diff.round()).abs() < 1e-4);
            assert!(e.decks[i].position > initial[i] && (i == 0 || e.decks[i].synced));
        }
        println!(
            "D saved {start:.6}–{end:.6} s, restored {:.6}–{:.6} s. A–C beats {:?}",
            a / rate,
            b / rate,
            &beats[..3]
        );
    });
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    app.stop_all();
    assert!(app.audio.inspect(|e| e.decks.iter().all(|d| !d.playing)));
}
