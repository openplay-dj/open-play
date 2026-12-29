mod boundary;
mod handoff;
use super::{
    Studio,
    recovery::{fixture_wav, settle},
};
use crate::engine::Deck;
use std::fs;

#[test]
fn autoplay_decode_yields_to_manual_transport_and_failed_load_stays_paused() {
    let dir = std::env::temp_dir().join(format!("openplay-autoplay-race-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let first = dir.join("first.wav");
    let next = dir.join("next.wav");
    let fixture = fixture_wav();
    fs::write(&first, &fixture).unwrap();
    fs::write(&next, &fixture).unwrap();

    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.autoplay_enabled());
    app.import(vec![first.clone(); 4], true);
    settle(&mut app);
    let source = app.library.index(&first).unwrap();
    let successor = app.library.add(next);
    app.hotcue(3, 0, false);
    app.set_autoplay(true);
    for d in 0..4 {
        app.act(d, Deck::toggle);
    }
    app.audio.edit(|engine| {
        for deck in &mut engine.decks {
            deck.seek(0.999);
        }
        engine.render(&mut [[0.; 2]; 128], 8000);
    });
    assert_eq!(app.autoplay_ended(), [Some(source); 4]);
    for d in 0..4 {
        app.advance_autoplay(d, source, successor, false);
        assert_eq!(app.autoplay_pending(d), Some(successor));
    }

    // One tick starts the shared decode. Only another tick can apply its result.
    app.tick();
    assert!(app.busy());
    app.act(0, Deck::toggle);
    app.act(1, Deck::stop);
    app.act(2, Deck::cue_down);
    app.finish_cues(false);
    app.act(2, Deck::cue_down);
    app.hotcue(3, 0, false);
    settle(&mut app);
    assert!(app.library.rows[successor].pcm_sha256.is_some());
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&first)));
    assert!((0..4).all(|d| app.autoplay_pending(d).is_none()));
    assert!(app.audio.edit(|e| e.decks[2].auditioning()));
    app.finish_cues(false);
    let playing = app.audio.edit(|e| e.decks.each_ref().map(|d| d.playing));
    assert_eq!(playing, [true, false, false, true]);
    let plays: Vec<_> = app
        .library
        .history()
        .iter()
        .map(|p| (p.row, p.deck))
        .collect();
    assert_eq!(plays, [0, 1, 2, 3, 0, 3].map(|d| (source, d)));

    app.act(0, Deck::stop);
    app.act(3, Deck::stop);
    let missing = app.library.add(dir.join("missing.wav"));
    app.act(1, Deck::toggle);
    app.audio.edit(|engine| {
        engine.decks[1].seek(0.999);
        engine.render(&mut [[0.; 2]; 128], 8000);
    });
    assert_eq!(app.autoplay_ended(), [None, Some(source), None, None]);
    app.advance_autoplay(1, source, missing, false);
    settle(&mut app);
    assert!(app.failed.contains(&missing));
    assert_eq!(app.loaded[1].as_ref(), Some(&first));
    assert!(app.autoplay_pending(1).is_none());
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert_eq!(app.library.history().len(), plays.len() + 1);
    assert_eq!(app.library.rows[missing].plays, 0);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autoplay_visible_order_and_manual_press_win_in_the_browser() {
    use super::{Context, frame, pointer, recovery::click_label, text_position};
    let root = std::env::temp_dir().join(format!("openplay-autoplay-ui-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    let paths = ["set-c", "omitted", "set-a", "set-b"].map(|name| root.join(format!("{name}.wav")));
    for file in &paths {
        fs::write(file, fixture_wav()).unwrap();
    }
    app.import(paths.to_vec(), true);
    settle(&mut app);
    let ctx = Context::default();
    crate::view::style(&ctx);
    app.search = "set-".into();
    click_label(&mut app, &ctx, "TRACK");
    click_label(&mut app, &ctx, "Autoplay off");
    assert!(app.autoplay_enabled());
    let finish = |app: &mut Studio| {
        app.audio.edit(|e| {
            e.decks[2].seek(0.999);
            e.render(&mut [[0.; 2]; 128], 8000);
        });
        frame(app, &ctx, vec![]);
    };
    app.act(2, Deck::toggle);
    click_label(&mut app, &ctx, "Library ▾");
    click_label(&mut app, &ctx, "Columns…");
    frame(&mut app, &ctx, vec![]);
    text_position(&mut app, &ctx, "Library columns");
    finish(&mut app);
    assert_eq!(app.autoplay_pending(2), Some(3));
    settle(&mut app);
    assert_eq!(app.loaded[2].as_ref(), Some(&paths[3]));
    assert!(app.audio.edit(|e| e.decks[2].playing));
    assert_eq!(app.library.rows[3].plays, 1);
    assert_eq!(app.library.history().last().unwrap().deck, 2);
    click_label(&mut app, &ctx, "Done");

    let pos = frame(&mut app, &ctx, vec![])
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            crate::egui::Shape::Text(t) if t.galley.text() == "Stop" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .filter(|p| p.x < 680.)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    finish(&mut app);
    assert_eq!(app.autoplay_pending(2), Some(0));
    // Deliver a real Stop press before the pending decode can install.
    app.tick();
    pointer(&mut app, &ctx, pos.x, pos.y, true);
    settle(&mut app);
    pointer(&mut app, &ctx, pos.x, pos.y, false);
    assert_eq!(app.loaded[2].as_ref(), Some(&paths[3]));
    assert_eq!(app.library.rows[0].plays, 0);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    // Pause all must win against both a queued decode on C and an end
    // on D that the browser has not yet consumed.
    let pause = text_position(&mut app, &ctx, "Pause all");
    app.act(1, Deck::toggle);
    app.act(2, Deck::toggle);
    finish(&mut app);
    assert_eq!(app.autoplay_pending(2), Some(0));
    app.tick();
    app.act(3, Deck::toggle);
    app.audio.edit(|e| {
        e.decks[3].seek(0.999);
        e.render(&mut [[0.; 2]; 128], 8000);
    });
    pointer(&mut app, &ctx, pause.x, pause.y, true);
    assert!(!app.autoplay_waiting());
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    settle(&mut app);
    assert_eq!(app.loaded[2].as_ref(), Some(&paths[3]));
    assert_eq!(app.loaded[3].as_ref(), Some(&paths[3]));
    assert_eq!(app.library.rows[0].plays, 0);
    // A later transport action must survive the hold and release.
    app.act(0, Deck::toggle);
    frame(&mut app, &ctx, vec![]);
    pointer(&mut app, &ctx, pause.x, pause.y, false);
    assert!(app.audio.edit(|e| e.decks[0].playing));
    app.audio.edit(|e| {
        e.decks[0].seek(0.999);
        e.render(&mut [[0.; 2]; 128], 8000);
    });
    frame(&mut app, &ctx, vec![]);
    assert!(!app.autoplay_waiting(), "last visible track should stop");
    let plays_before = app.library.rows[0].plays;
    // Pressing a library Load button must claim C before an older
    // automatic successor can start. Only release loads the chosen row.
    let load = frame(&mut app, &ctx, vec![])
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            crate::egui::Shape::Text(t) if t.galley.text() == "C" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .filter(|p| p.x > 1200. && p.y > 700.)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    app.act(2, Deck::toggle);
    finish(&mut app);
    assert_eq!(app.autoplay_pending(2), Some(0));
    app.tick();
    pointer(&mut app, &ctx, load.x, load.y, true);
    settle(&mut app);
    assert_eq!(
        app.loaded[2].as_ref(),
        Some(&paths[3]),
        "late autoplay won during hold"
    );
    assert_eq!(app.library.rows[0].plays, plays_before);
    assert!(!app.audio.edit(|e| e.decks[2].playing));
    pointer(&mut app, &ctx, load.x, load.y, false);
    settle(&mut app);
    assert_eq!(app.loaded[2].as_ref(), Some(&paths[2]));
    assert!(!app.audio.edit(|e| e.decks[2].playing));
    click_label(&mut app, &ctx, "History");
    text_position(&mut app, &ctx, "Autoplay N/A");
    assert!(!app.autoplay_enabled() && !app.audible);
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn autoplay_prepare_reserves_distinct_rows_until_disarmed() {
    use super::{Context, frame, pointer, recovery::click_label, text_position};
    let root =
        std::env::temp_dir().join(format!("openplay-autoplay-prepare-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    let files = ["first", "second", "third", "fourth"].map(|s| root.join(format!("{s}.wav")));
    for file in &files {
        fs::write(file, fixture_wav()).unwrap();
    }
    app.import(files.to_vec(), true);
    settle(&mut app);
    for row in [2, 3, 1, 0] {
        app.library.add_to_prepare(row);
    }
    let ctx = Context::default();
    click_label(&mut app, &ctx, "Prepare");
    click_label(&mut app, &ctx, "Autoplay off");
    let toggle = text_position(&mut app, &ctx, "Autoplay on");
    app.act(2, Deck::toggle);
    app.act(3, Deck::toggle);
    app.audio.edit(|e| {
        e.decks[2].seek(0.999);
        e.decks[3].seek(0.999);
        e.render(&mut [[0.; 2]; 128], 8000);
    });
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.autoplay_pending(2), Some(1));
    assert_eq!(app.autoplay_pending(3), Some(0));
    app.tick();
    pointer(&mut app, &ctx, toggle.x, toggle.y, true);
    settle(&mut app);
    assert!(!app.autoplay_waiting());
    assert_eq!(app.library.prepared(), [1, 0]);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    pointer(&mut app, &ctx, toggle.x, toggle.y, false);
    assert!(!app.autoplay_enabled());
    assert_eq!(app.library.history().len(), 2);
    assert_eq!(app.loaded, files.map(Some));
    drop(app);
    fs::remove_dir_all(root).unwrap();
}
