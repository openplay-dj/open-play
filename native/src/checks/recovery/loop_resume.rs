use super::*;

#[test]
fn restore_keeps_shared_loop_and_positions_without_rearming_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-loop-resume-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let path = dir.join("shared.wav");
    fs::write(&path, fixture_wav()).unwrap();
    let color = Some([0x88, 0x44, 0xbb]);
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        assert!(!app.audible && !app.cue_output);
        app.import(vec![path.clone(); 4], true);
        settle(&mut app);
        app.change_grid(
            0,
            studio::timing::Timing {
                fixed: Some(120.),
                ..Default::default()
            },
        );
        app.library.maintain_sync_on_load = true;
        app.set_autoplay(true);
        app.edit_loop(3, |d| d.recall_loop(1., 10.));
        app.saved_loop(3, 7, false);
        app.label_pad(3, true, 7, "Drop", color, None).unwrap();
        app.edit_loop(3, |d| d.recall_loop(2., 4.));
        app.save_selected_loop(3);
        assert_eq!(app.loop_save_target(3), Some((7, 7)));
        app.audio.edit(|e| {
            e.decks[3].toggle();
            e.render(&mut [[0.; 2]; 10_000], 8000);
            e.set_rate(3, 1.04).unwrap();
            let d = &e.decks[3];
            assert!(d.playing && d.rate == 1.04);
            assert_eq!(d.loop_range(), Some((16000., 32000.)));
            assert_eq!(d.position, 26000.);
            for (deck, at) in e.decks.iter_mut().zip([0.1, 0.2, 0.3]) {
                deck.seek(at);
            }
            // Manual loops release Sync. Leave a real paused follower on B.
            e.decks[0].toggle();
            e.sync(1).unwrap();
            assert!(e.decks[1].synced && !e.decks[1].playing);
        });
    }

    // A and D may advance between the render probe and the final checkpoint.
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    let expected: [f64; 4] =
        std::array::from_fn(|i| json["session"]["decks"][i]["seconds"].as_f64().unwrap() * 8000.);
    assert!(expected[0] >= 8000. && (16000. ..32000.).contains(&expected[3]));
    assert_eq!(&expected[1..3], &[16000., 24000.]);
    let mut resumed = Studio::new(2, Some(state), false).unwrap();
    assert!(resumed.loaded.iter().all(Option::is_none));
    let ctx = Context::default();
    click_label(&mut resumed, &ctx, "Restore decks");
    settle(&mut resumed);
    frame(&mut resumed, &ctx, vec![]);
    assert_eq!(resumed.count, 4);
    assert_eq!(resumed.library.rows.len(), 1);
    assert!(resumed.loaded.iter().all(|p| p.as_ref() == Some(&path)));
    assert_eq!(resumed.library.rows[0].loops[7], Some([2., 4.]));
    assert_eq!(resumed.library.rows[0].pad_label(true, 7), ("Drop", color));
    assert_eq!(resumed.loop_save_target(3), Some((0, 0)));
    assert!(!resumed.can_reloop(3));
    assert!(!resumed.autoplay_enabled() && !resumed.autoplay_waiting());
    assert!(resumed.pending.iter().all(Option::is_none));
    assert!(!resumed.audible && !resumed.cue_output);
    let (silent, restored) = resumed.audio.edit(|e| {
        let mut out = [[0.; 2]; 256];
        e.render(&mut out, 8000);
        (
            out == [[0.; 2]; 256],
            e.decks.each_ref().map(|d| {
                (
                    d.position,
                    !d.playing
                        && !d.synced
                        && d.rate == 1.
                        && d.loop_range().is_none()
                        && d.pending_loop_in().is_none(),
                )
            }),
        )
    });
    assert!(silent);
    for ((actual, idle), at) in restored.into_iter().zip(expected) {
        assert!(
            idle && (actual - at).abs() < 1e-6,
            "restored {actual} vs {at}"
        );
    }
    println!("Restored A-D at {expected:?} frames, stopped and silent");
    drop(resumed);
    fs::remove_dir_all(dir).unwrap();
}
