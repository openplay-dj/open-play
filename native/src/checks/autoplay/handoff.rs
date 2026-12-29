use super::super::{Context, Studio, frame, recovery};
use crate::{engine::Deck, studio::timing::Timing, view};
use std::{fs, sync::Arc};

#[test]
fn autoplay_replaces_ended_master_without_retiming_linked_decks() {
    for maintain in [false, true] {
        exercise(maintain);
    }
}

fn exercise(maintain: bool) {
    struct Files(std::path::PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let dir = std::env::temp_dir().join(format!("openplay-handoff-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let files = Files(dir);
    let paths = ["a", "b", "spare", "ending", "next"].map(|s| files.0.join(format!("{s}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths[..4].to_vec(), true);
    recovery::settle(&mut app);
    for (d, bpm) in [125., 115., 130., 120.].into_iter().enumerate() {
        app.change_grid(
            d,
            Timing {
                fixed: Some(bpm),
                ..Default::default()
            },
        );
    }
    let successor = app.library.add(paths[4].clone());
    app.library.edit_row(successor).timing.fixed = Some(108.);
    app.library.maintain_sync_on_load = maintain;
    app.set_autoplay(true);
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let epochs = app.deck_epoch;
    let spare = app.audio.edit(|e| {
        for (deck, at) in e.decks.iter_mut().zip([0.2, 0.4, 0.6, 0.79]) {
            deck.seek(at);
        }
        let c = &e.decks[2];
        (c.position, c.rate, c.track.clone().unwrap())
    });
    app.act(3, Deck::toggle);
    for d in [0, 1] {
        app.sync_deck(d).unwrap();
        app.act(d, Deck::toggle);
    }
    let beats = |deck: &Deck| deck.grid.as_ref().unwrap().beat_at(deck.position);
    let (before, after, offset) = app.audio.edit(|e| {
        let before = e.master_deck;
        e.decks[3].seek(0.99);
        let delta = beats(&e.decks[1]) - beats(&e.decks[0]);
        e.render(&mut [[0.; 2]; 1024], 8000);
        (before, e.master_deck, delta)
    });
    assert_eq!((before, after), (Some(3), Some(0)));
    // Let the browser consume the real end, choose the next row and start its decode.
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.autoplay_pending(3), Some(successor));
    recovery::settle(&mut app);
    assert_eq!(app.timing_row(3), Some(successor));
    assert_eq!(app.library.rows[successor].plays, 1);
    assert_eq!(&epochs[..3], &app.deck_epoch[..3]);
    assert!(!app.audible && !app.autoplay_waiting());
    // The muted worker also advances between edits. Measure a contiguous
    // span under one lock, and check phase across the full replacement.
    let (master, state, c_unchanged) = app.audio.edit(|e| {
        let start = e.decks.each_ref().map(beats);
        e.render(&mut [[0.; 2]; 1600], 8000);
        let state = std::array::from_fn::<_, 4, _>(|i| {
            let d = &e.decks[i];
            (d.playing, d.synced, beats(d), beats(d) - start[i])
        });
        let c = &e.decks[2];
        let unchanged = (c.position, c.rate) == (spare.0, spare.1)
            && Arc::ptr_eq(c.track.as_ref().unwrap(), &spare.2);
        (e.master_deck, state, unchanged)
    });
    let [a, b, c, d] = state;
    assert_eq!(master, Some(0));
    assert!(a.0 && b.0 && b.1);
    assert!((b.2 - a.2 - offset).abs() < 1e-6);
    assert!((a.3 - 0.4).abs() < 1e-6 && (b.3 - 0.4).abs() < 1e-6);
    assert!(d.0);
    assert_eq!(
        d.1, maintain,
        "replacement D with Maintain Sync = {maintain}"
    );
    if maintain {
        let phase = d.2 - a.2;
        assert!((phase - phase.round()).abs() < 1e-6);
        assert!((d.3 - 0.4).abs() < 1e-6);
    } else {
        assert!((d.3 - 0.36).abs() < 1e-6);
    }
    assert!(c_unchanged && !c.0 && !c.1);
    app.stop_all();
}
