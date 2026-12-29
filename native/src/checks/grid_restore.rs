mod octave;
mod playhead;
mod reloop;

use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn restore_ungridded_copies_releases_playing_and_armed_followers() {
    let source = std::env::temp_dir().join(format!("openplay-grid-{}.wav", std::process::id()));
    let mut silent = fixture_wav();
    silent[44..].fill(0);
    fs::write(&source, silent).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(source).unwrap();

    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    let master = app.audio.edit(|e| {
        for deck in &mut e.decks {
            deck.seek(0.9);
        }
        e.decks[0].toggle();
        e.decks[1].toggle();
        for d in 1..4 {
            e.sync(d)?;
        }
        Ok::<_, String>(e.master_deck)
    });
    assert_eq!(master.unwrap(), Some(0));

    let ctx = Context::default();
    app.editor = Some((3, 120.));
    click_label(&mut app, &ctx, "Restore analysis");
    let (master, decks) = app.audio.edit(|e| {
        (
            e.master_deck,
            e.decks
                .each_ref()
                .map(|d| (d.playing, d.grid.is_some(), d.synced, d.sync_loss.is_some())),
        )
    });
    assert!(master.is_none());
    assert_eq!(
        decks,
        [
            (true, false, false, false),
            (true, false, false, true),
            (false, false, false, true),
            (false, false, false, true),
        ]
    );
    click_label(&mut app, &ctx, "Undo last edit");
    assert!(app.audio.edit(|e| {
        e.master_deck.is_none() && e.decks.iter().all(|d| d.grid.is_some() && !d.synced)
    }));
}

#[test]
fn drift_draft_requires_review_and_explicit_save() {
    let root = std::env::temp_dir().join(format!("openplay-drift-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("drift.wav");
    let file = root.join("state.json");
    let mut wav = fixture_wav();
    let frames = 8000 * 320;
    wav.truncate(44);
    wav[4..8].copy_from_slice(&(frames * 2 + 36u32).to_le_bytes());
    wav[40..44].copy_from_slice(&(frames * 2u32).to_le_bytes());
    wav.resize(44 + frames as usize * 2, 0);
    for beat in 0usize..640 {
        // Start on a fixed grid. Gain 1/4 ms per beat after three minutes.
        let at = 1000 + beat * 4000 - beat.saturating_sub(360) * 2;
        for i in at..at + 40 {
            wav[44 + i * 2..46 + i * 2].copy_from_slice(&12000i16.to_le_bytes());
        }
    }
    fs::write(&source, &wav).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    let original = studio::timing::Timing {
        fixed: Some(120.),
        anchor: 0.125,
        ..Default::default()
    };
    app.change_grid(3, original.clone());
    let ctx = Context::default();
    view::style(&ctx);
    let stage = |app: &mut Studio| {
        app.editor = Some((3, 120.));
        click_label(app, &ctx, "Check drift");
        await_button(app, &ctx, "Stage correction");
        click_label(app, &ctx, "Stage correction");
        text_position(app, &ctx, "Save grid");
        assert_eq!(app.library.rows[0].timing, original);
    };
    stage(&mut app);
    app.editor = None;
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.library.rows[0].timing, original);
    stage(&mut app);
    click_label(&mut app, &ctx, "Save grid");
    let saved = app.library.rows[0].timing.clone();
    assert!(!saved.markers.is_empty());
    app.audio.edit(|e| {
        for d in &e.decks {
            let expected = 1000. + 600. * 4000. - 240. * 2.;
            let error = d.grid.as_ref().unwrap().frame_at(600.) - expected;
            println!("Late beat error after save {:.2} ms", error / 8.);
            assert!(!d.playing && error.abs() < 80.);
        }
    });
    drop(app);
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    assert_eq!(app.library.rows[0].timing, saved);
    app.restore_session();
    settle(&mut app);
    app.editor = Some((3, 120.));
    click_label(&mut app, &ctx, "Lock beat grid");
    click_label(&mut app, &ctx, "Undo last edit");
    assert!(app.library.rows[0].grid_locked);
    assert_eq!(app.library.rows[0].timing, saved);
    click_label(&mut app, &ctx, "Lock beat grid");
    click_label(&mut app, &ctx, "Undo last edit");
    assert_eq!(app.library.rows[0].timing, original);
    assert_eq!(fs::read(&source).unwrap(), wav);
    drop(app);
    let reopened = library::Library::open(Some(file)).unwrap();
    assert_eq!(reopened.rows[0].timing, original);
    assert!(reopened.rows[0].previous_timing.is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn existing_relative_grid_keeps_its_clock_after_relink() {
    use crate::grid::Phase;
    let root = std::env::temp_dir().join(format!("openplay-clock-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = root.join("original.wav");
    let moved = root.join("moved.wav");
    let file = root.join("state.json");
    let mut wav = fixture_wav();
    for (i, frame) in wav[44..].chunks_exact_mut(2).enumerate() {
        let v: i16 = match i % 4000 {
            640..=680 => 8000,
            1120..=1160 => 24000,
            _ => 0,
        };
        frame.copy_from_slice(&v.to_le_bytes());
    }
    fs::write(&src, &wav).unwrap();
    let mut app = Studio::new(2, Some(file.clone()), false).unwrap();
    app.import(vec![src.clone()], true);
    settle(&mut app);
    assert_eq!(app.library.rows[0].phase, Phase::BassAttack);
    let at = |app: &mut Studio| {
        app.audio
            .edit(|e| e.decks[0].grid.as_ref().unwrap().frame_at(5.))
    };
    let fresh = at(&mut app);
    assert!((fresh - 20640.).abs() < 40.);
    drop(app);
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let row = &mut state["rows"][0];
    assert!(row.as_object_mut().unwrap().remove("phase").is_some());
    row["grid_locked"] = true.into();
    row["timing"]["shift"] = 0.01.into();
    fs::write(&file, serde_json::to_vec(&state).unwrap()).unwrap();
    let mut app = Studio::new(2, Some(file.clone()), false).unwrap();
    app.restore_session();
    settle(&mut app);
    let original = at(&mut app);
    assert!((original - 21200.).abs() < 40.);
    fs::rename(&src, &moved).unwrap();
    app.relink(0, moved.clone());
    settle(&mut app);
    drop(app);
    let mut app = Studio::new(2, Some(file), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert_eq!(app.library.rows[0].phase, Phase::Legacy);
    assert!(app.library.rows[0].grid_locked);
    assert_eq!(app.library.rows[0].path, moved);
    assert_eq!(at(&mut app), original);
    let ctx = Context::default();
    view::style(&ctx);
    app.editor = Some((0, 120.));
    click_label(&mut app, &ctx, "Lock beat grid");
    for action in ["Discard", "Save grid"] {
        click_label(&mut app, &ctx, "Reanalyze beats");
        await_button(&mut app, &ctx, action);
        assert_eq!(at(&mut app), original);
        assert!(!app.audio.edit(|e| e.decks[0].playing));
        click_label(&mut app, &ctx, action);
    }
    assert!((at(&mut app) - fresh).abs() < 0.01);
    click_label(&mut app, &ctx, "Undo last edit");
    assert_eq!(at(&mut app), original);
    assert_eq!(fs::read(moved).unwrap(), wav);
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

fn await_button(app: &mut Studio, ctx: &Context, label: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let frame = frame(app, ctx, vec![]);
        let captions: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        if captions.contains(&label) {
            break;
        }
        assert!(
            Instant::now() < end,
            "{:?}",
            &captions[captions.len().saturating_sub(14)..]
        );
        std::thread::sleep(Duration::from_millis(6));
    }
}

#[test]
fn reanalysis_follows_current_deck_and_never_replaces_a_new_track() {
    let root = std::env::temp_dir().join(format!("openplay-reanalysis-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("onbeat.wav");
    let other = root.join("quiet.wav");
    let mut wav = fixture_wav();
    fs::write(&source, &wav).unwrap();
    wav[44..].fill(0);
    fs::write(&other, wav).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source; 4], true);
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(119.),
            ..Default::default()
        },
    );
    app.editor = Some((3, 119.));
    click_label(&mut app, &ctx, "Reanalyze beats");
    let replacement = app.library.add(other.clone());
    app.request(replacement, 3);
    settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&other));
    app.editor = Some((3, 120.));
    await_button(&mut app, &ctx, "Reanalyze beats");
    click_label(&mut app, &ctx, "Reanalyze beats");
    await_button(&mut app, &ctx, "No reliable pulse found. Grid unchanged.");
    app.editor = Some((1, 119.));
    app.act(0, engine::Deck::toggle);
    app.audio.edit(|e| e.sync(1).unwrap());
    click_label(&mut app, &ctx, "Reanalyze beats");
    await_button(&mut app, &ctx, "Save grid");
    assert_eq!(app.library.rows[0].timing.fixed, Some(119.));
    click_label(&mut app, &ctx, "Save grid");
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks[0].playing && e.decks[1].synced && !e.decks[1].playing);
        for d in &e.decks[..3] {
            assert!((d.grid.as_ref().unwrap().bpm - 120.).abs() < 0.1);
        }
        assert!(e.decks[3].grid.is_none() && !e.decks[3].playing);
    });
    app.stop_all();
    drop(app);
    fs::remove_dir_all(root).unwrap();
}
