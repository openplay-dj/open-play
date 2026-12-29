use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::{fs, sync::Arc};

#[test]
fn instant_double_after_source_disappears_keeps_nudged_phase_without_adding_output() {
    let dir = std::env::temp_dir().join(format!("openplay-double-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("source.wav");
    fs::write(&file, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![file.clone(); 3], true);
    settle(&mut app);
    fs::remove_file(file).unwrap();
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.audio.edit(|e| {
        e.decks[0].toggle();
        e.set_rate(0, 1.03).unwrap();
        e.sync(2).unwrap();
        e.decks[2].toggle();
        e.transport_changed();
        e.decks[2].bend = 0.04;
        e.render(&mut [[0.; 2]; 500], 8000);
    });
    app.double(3);
    assert!(app.loaded[3].is_none());
    app.audio.edit(|e| {
        e.decks[2].bend = 0.;
        e.decks[2].gain = 0.57;
        e.decks[2].trim_db = -3.;
        e.decks[2].toggle_loop().unwrap();
        e.decks[3].eq[0] = -6.;
        e.decks[2].route = engine::Route::Right;
        // A is muted, C is live behind the crossfader. D bypasses the fader,
        // so copying the source mute or routing would invalidate the check.
        e.decks[0].muted = true;
        e.crossfade = -1.;
        e.decks[3].route = engine::Route::Thru;
        e.render(&mut [[0.; 2]; 500], 8000);
    });
    assert_eq!(app.double_source(3), Some(2));
    click_label(&mut app, &Context::default(), "Double C");
    assert!(!app.busy() && app.loaded[3].is_some(), "{}", app.message);
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        let [a, _, c, d] = &e.decks;
        assert!((a.position - c.position).abs() > 10.);
        assert!(Arc::ptr_eq(
            c.track.as_ref().unwrap(),
            d.track.as_ref().unwrap()
        ));
        assert_eq!(d.position, c.position);
        assert!(d.synced && d.muted && d.playing && !c.muted);
        assert_eq!(d.route, engine::Route::Thru);
        assert_eq!(d.loop_range(), c.loop_range());
        assert_eq!((d.gain, d.trim_db, d.eq[0]), (0.8, 0., -6.));
        e.set_rate(0, 1.09).unwrap();
        let mut out = vec![[0.; 2]; 24576];
        e.render(&mut out, 8000);
        assert!(out.iter().all(|frame| *frame == [0.; 2]));
        assert!(e.peaks[3] > 0.);
        assert_eq!(e.decks[2].position, e.decks[3].position);
        assert_eq!(e.decks[3].rate, 1.09);
        e.decks[3].muted = false;
        e.render(&mut out[..1024], 8000);
        assert!(e.master_peak > 0.);
    });
    app.double(3);
    assert!(app.message.contains("Pause"));
    app.act(2, engine::Deck::pause);
    app.act(3, engine::Deck::pause);
    app.audio.edit(|e| e.decks[3].seek(0.7));
    let epoch = app.deck_epoch[3];
    app.pads = Some(3);
    click_label(&mut app, &Context::default(), "Double C");
    assert!(
        app.audio
            .edit(|e| !e.decks[3].playing && e.decks[3].position == e.decks[2].position)
    );
    assert_ne!(epoch, app.deck_epoch[3]);
    assert_eq!(app.double_source(1), Some(0));
    fs::remove_dir(dir).unwrap();
}
