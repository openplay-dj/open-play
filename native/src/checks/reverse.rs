use super::*;
use std::sync::Arc;

#[test]
#[ignore = "requires four distinct local audio paths in OPEN_PLAY_TEST_TRACKS"]
fn muted_reverse_four_local_sources() {
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(paths, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.loaded.iter().all(Option::is_some));
    assert_eq!(app.library.rows.len(), 4);
    assert!(app.library.rows.iter().all(|row| !row.overview.is_empty()));
    let ctx = Context::default();
    view::style(&ctx);
    let before = app
        .audio
        .edit(|e| e.decks.each_ref().map(|deck| deck.track.clone().unwrap()));
    for d in 0..4 {
        app.act(d, engine::Deck::toggle);
    }
    app.audio.edit(|e| {
        for deck in &mut e.decks {
            deck.seek(0.4);
        }
    });
    for d in 0..4 {
        app.pads = Some(d);
        recovery::click_label(&mut app, &ctx, "Reverse");
        let out = frame(&mut app, &ctx, vec![]);
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="REV"))
        );
        app.audio.edit(|e| {
            let positions = e.decks.each_ref().map(|deck| deck.position);
            let mut block = [[0.; 2]; 1024];
            e.render(&mut block, 48000);
            for (i, ch) in e.decks.iter().enumerate() {
                assert!(ch.playing && Arc::ptr_eq(ch.track.as_ref().unwrap(), &before[i]));
                let delta = ch.position - positions[i];
                assert_eq!(ch.reverse, i == d);
                let step = before[i].rate as f64 / 48000. * 1024.;
                assert!((delta - if i == d { -step } else { step }).abs() < 1e-4);
            }
            assert!(block.iter().flatten().all(|s| s.is_finite()));
            println!(
                "Deck {d} reversed, active channels {}, master peak {:.4}",
                e.peaks.iter().filter(|&&x| x > 0.).count(),
                e.master_peak
            );
        });
        recovery::click_label(&mut app, &ctx, "Reverse");
        app.audio.edit(|e| {
            let at = e.decks[d].position;
            e.render(&mut [[0.; 2]; 512], 48000);
            assert!(e.decks[d].position > at && !e.decks[d].reverse);
        });
    }
    app.stop_all();
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
}
