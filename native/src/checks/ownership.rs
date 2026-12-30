use super::*;
use std::{fs, sync::Arc};

mod library_load;

#[test]
fn replacing_d_does_not_transfer_play_or_cue_to_a_different_load() {
    let path = std::env::temp_dir().join(format!("openplay-ownership-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    for i in 0..3 {
        app.act(i, engine::Deck::toggle);
    }
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let source = |app: &Studio| app.audio.edit(|e| e.decks[3].track.clone().unwrap());
    let paused = |app: &Studio| app.audio.edit(|e| !e.decks[3].playing);
    let play = |app: &mut Studio, pressed| pointer(app, &ctx, 897., 579., pressed);

    // No UI frame intervenes. Even a reload of the same path must invalidate
    // a press that predates the request.
    let old = source(&app);
    play(&mut app, true);
    app.request(0, 3);
    recovery::settle(&mut app);
    play(&mut app, false);
    assert!(!Arc::ptr_eq(&old, &source(&app)) && paused(&app));

    // The first draw after request starts the decode but cannot install it.
    // Settle without UI frames to force the handoff before pointer release.
    app.request(0, 3);
    play(&mut app, true);
    assert_eq!(app.pending[3], Some(0));
    recovery::settle(&mut app);
    play(&mut app, false);
    assert!(paused(&app));

    app.request(0, 3);
    pointer(&mut app, &ctx, 833., 579., true);
    assert_eq!(app.pending[3], Some(0));
    assert!(!app.held[3] && paused(&app));
    recovery::settle(&mut app);
    pointer(&mut app, &ctx, 833., 579., false);

    // Hold Stop through a manual reload. A release-only cancellation loses the
    // old deck as soon as the worker responds.
    let before_stop = source(&app);
    app.request(0, 3);
    app.tick(); // Start decoding before the Stop press.
    pointer(&mut app, &ctx, 954., 579., true);
    assert_eq!(app.pending[3], None);
    recovery::settle(&mut app);
    pointer(&mut app, &ctx, 954., 579., false);
    assert!(Arc::ptr_eq(&before_stop, &source(&app)) && paused(&app));
    assert!(app.audio.edit(|e| e.decks[..3].iter().all(|d| d.playing)));

    // Stop remains deck-owned and can cancel a load across the same boundary.
    let before_stop = source(&app);
    pointer(&mut app, &ctx, 954., 579., true);
    app.request(0, 3);
    pointer(&mut app, &ctx, 954., 579., false);
    assert_eq!(app.pending[3], None);
    recovery::settle(&mut app);
    assert!(Arc::ptr_eq(&before_stop, &source(&app)) && paused(&app));

    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 897., 579.);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| d.playing)));
    app.stop_all();
    fs::remove_file(path).unwrap();
}

#[test]
fn cancel_empty_d_preserves_shared_b_load() {
    let path = std::env::temp_dir().join(format!("openplay-empty-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    let row = app.library.add(path.clone());
    app.request(row, 1);
    app.request(row, 3);
    let ctx = Context::default();
    view::style(&ctx);
    let pos = tempo_controls::label(&frame(&mut app, &ctx, vec![]), "Cancel load D");
    pointer(&mut app, &ctx, pos.x, pos.y, true);
    assert!(app.pending[3].is_none());
    recovery::settle(&mut app);
    pointer(&mut app, &ctx, pos.x, pos.y, false);
    fs::remove_file(&path).unwrap();
    assert_eq!(app.loaded[1].as_ref(), Some(&path));
    assert!(app.loaded[3].is_none());
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
}

#[test]
fn prepare_autoplay_drops_removed_successor_during_decode() {
    let dir = std::env::temp_dir().join(format!("openplay-unqueue-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let files = ["next", "ending"].map(|s| dir.join(format!("{s}.wav")));
    for file in &files {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let trial = |retain, remove| {
        let mut app = Studio::new(4, None, false).unwrap();
        app.import(vec![files[0].clone(), files[1].clone()], true);
        recovery::settle(&mut app);
        app.library.retain_prepared = retain;
        for row in [1, 0] {
            app.library.add_to_prepare(row);
        }
        let ctx = Context::default();
        recovery::click_label(&mut app, &ctx, "Prepare");
        recovery::click_label(&mut app, &ctx, "Autoplay off");
        app.act(1, engine::Deck::toggle);
        app.audio.edit(|e| {
            e.decks[1].seek(0.999);
            e.render(&mut [[0.; 2]; 128], 8000);
        });
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.autoplay_pending(1), Some(0));
        app.tick();
        if remove {
            assert!(app.library.remove_from_prepare(0));
        } else {
            // A manual launch consumes this Prepare entry unless Retain is on.
            app.act(0, engine::Deck::toggle);
        }
        recovery::settle(&mut app);
        assert!(app.autoplay_enabled() && !app.autoplay_waiting() && !app.audible);
        (
            app.loaded[1].clone(),
            app.audio.edit(|e| e.decks[1].playing),
            app.library.rows[0].plays,
        )
    };
    let consumed = trial(false, false);
    let removed = trial(true, true);
    let retained = trial(true, false);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(consumed, (Some(files[1].clone()), false, 1));
    assert_eq!(removed, (Some(files[1].clone()), false, 0));
    assert_eq!(retained, (Some(files[0].clone()), true, 2));
}

#[test]
fn performance_replacement_press_claims_only_its_autoplay_destination() {
    check_performance_claims("replacement", &["Double A", "Unload"]);
}

#[test]
fn held_saved_loop_claims_its_autoplay_destination_before_release() {
    check_performance_claims("loop", &["L1"]);
}

fn check_performance_claims(case: &str, labels: &[&str]) {
    let dir =
        std::env::temp_dir().join(format!("openplay-pad-claim-{case}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let [ending, next] = ["ending", "next"].map(|s| dir.join(format!("{s}.wav")));
    for path in [&ending, &next] {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    for &label in labels {
        let mut app = Studio::new(4, None, false).unwrap();
        app.import(vec![ending.clone(); 4], true);
        recovery::settle(&mut app);
        let successor = app.library.add(next.clone());
        if label == "L1" {
            app.library.edit_row(0).loops[0] = Some([2., 4.]);
        }
        app.set_autoplay(true);
        app.pads = Some(1);
        let ctx = Context::default();
        view::style(&ctx);
        frame(&mut app, &ctx, vec![]);
        let pos = tempo_controls::label(&frame(&mut app, &ctx, vec![]), label);
        for d in [0, 1, 3] {
            app.act(d, engine::Deck::toggle);
        }
        app.audio.edit(|e| {
            for d in [1, 3] {
                e.decks[d].seek(0.999);
            }
            e.render(&mut [[0.; 2]; 128], 8000);
        });
        assert_eq!(app.autoplay_ended(), [None, Some(0), None, Some(0)]);
        for d in [1, 3] {
            app.advance_autoplay(d, 0, successor, false);
        }
        app.tick(); // Start the shared decode before pressing the button.
        assert_eq!(app.autoplay_pending(1), Some(successor));
        let epoch = app.deck_epoch[1];
        pointer(&mut app, &ctx, pos.x, pos.y, true);
        recovery::settle(&mut app);
        assert_eq!(app.deck_epoch[1], epoch, "{label}");
        assert_eq!(app.loaded[1].as_ref(), Some(&ending));
        assert_eq!(app.loaded[3].as_ref(), Some(&next));
        assert!(
            app.audio
                .edit(|e| !e.decks[1].playing && e.decks[3].playing)
        );
        if label == "L1" {
            assert!(app.audio.edit(|e| e.decks[1].loop_range().is_none()));
        }

        pointer(&mut app, &ctx, pos.x, pos.y, false);
        assert!(!app.audible && app.autoplay_enabled());
        if label == "Double A" {
            assert!(app.audio.edit(|e| e.decks[1].playing && e.decks[1].muted));
        } else if label == "L1" {
            let state = app.audio.edit(|e| {
                let deck = &e.decks[1];
                (deck.loop_range(), deck.position, deck.playing)
            });
            assert_eq!(state, (Some((16000., 32000.)), 16000., false));
            assert_eq!(app.library.rows[successor].loops[0], None);
        } else {
            assert!(app.loaded[1].is_none());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn prepare_remove_press_and_requeue_retire_old_autoplay() {
    let dir = std::env::temp_dir().join(format!("openplay-unqueue-hold-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let files = ["next", "ending"].map(|s| dir.join(format!("{s}.wav")));
    for file in &files {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(files.to_vec(), true);
    recovery::settle(&mut app);
    for row in [1, 0] {
        assert!(app.library.add_to_prepare(row));
    }
    let ctx = Context::default();
    view::style(&ctx);
    recovery::click_label(&mut app, &ctx, "Prepare");
    recovery::click_label(&mut app, &ctx, "Autoplay off");
    app.act(1, engine::Deck::toggle);
    let pos = text_position(&mut app, &ctx, "Remove");
    app.audio.edit(|e| {
        e.decks[1].seek(0.999);
        e.render(&mut [[0.; 2]; 128], 8000);
    });
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.autoplay_pending(1), Some(0));
    app.tick();
    pointer(&mut app, &ctx, pos.x, pos.y, true);
    recovery::settle(&mut app);
    let held = (app.loaded[1].clone(), app.library.prepared().to_vec());
    pointer(&mut app, &ctx, pos.x, pos.y, false);
    assert!(app.library.prepared().is_empty());
    assert!(app.library.add_to_prepare(0));

    // Playing the next song on A consumes the reservation on B. Re-adding
    // the same song while the decoder is running must not revive it.
    app.advance_autoplay(1, 1, 0, true);
    assert_eq!(app.autoplay_pending(1), Some(0));
    app.tick();
    app.act(0, engine::Deck::toggle);
    assert!(app.library.add_to_prepare(0));
    recovery::settle(&mut app);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(held, (Some(files[1].clone()), vec![0]));
    assert_eq!(app.loaded[1].as_ref(), Some(&files[1]));
    assert_eq!(app.library.prepared(), [0]);
    assert_eq!(app.library.rows[0].plays, 1);
    assert!(!app.audible && app.autoplay_enabled() && !app.autoplay_waiting());
    assert!(
        app.audio
            .edit(|e| e.decks[0].playing && !e.decks[1].playing)
    );
}
