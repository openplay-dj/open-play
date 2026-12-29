mod gain;
mod real;
mod window;
mod window_ui;
use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;
use studio::analysis::Options;

struct Set(std::path::PathBuf);

impl Set {
    fn build(name: &str) -> (Self, Studio) {
        let path = std::env::temp_dir().join(format!("openplay-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let set = Self(path);
        let mut app = set.open();
        for name in ["set-a", "set-b", "set-c", "outside"] {
            let path = set.0.join(format!("{name}.wav"));
            fs::write(&path, fixture_wav()).unwrap();
            app.library.add(path);
        }
        (set, app)
    }

    fn open(&self) -> Studio {
        Studio::new(4, Some(self.0.join("library.json")), false).unwrap()
    }
}
impl Drop for Set {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn selective_analysis_through_browser_and_reopen() {
    let (set, mut app) = Set::build("analysis-ui");
    app.library.edit_row(0).key = Some("Gm".into());
    app.library.edit_row(1).timing.fixed = Some(137.);
    app.library.edit_row(2).grid_locked = true;
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, label| click_label(app, &ctx, label);
    click(&mut app, "set-a");
    click(&mut app, "Library ▾");
    click(&mut app, "Analyze…");
    click(&mut app, "Key");
    click(&mut app, "Loudness");
    click(&mut app, "Analyze");
    settle(&mut app);
    let row = &app.library.rows[0];
    assert!(
        row.batch_grid && !row.overview.is_empty(),
        "{}",
        app.message
    );
    assert!((row.timing.fixed.unwrap() - 120.).abs() < 0.1);
    assert_eq!(row.key.as_deref(), Some("Gm"));
    assert!(app.library.rows[1..].iter().all(|r| r.overview.is_empty()));
    app.search = "set-".into();
    click(&mut app, "Library ▾");
    click(&mut app, "Analyze…");
    click(&mut app, "All results");
    click(&mut app, "Replace saved BPM");
    click(&mut app, "Analyze");
    settle(&mut app);
    assert!(
        app.library.rows[0]
            .previous_timing
            .as_ref()
            .unwrap()
            .fixed
            .is_some(),
        "{}",
        app.message
    );
    assert!(app.library.rows[1..].iter().all(|r| r.overview.is_empty()));
    assert_eq!(app.library.rows[1].timing.fixed, Some(137.));
    app.library
        .export_backup(&set.0.join("backup.json"))
        .unwrap();
    assert!(
        library::Library::read_backup(&set.0.join("backup.json"))
            .unwrap()
            .rows[0]
            .batch_grid
    );
    drop(app);
    let mut app = set.open();
    assert!(app.library.rows[0].batch_grid);
    app.request(0, 3);
    settle(&mut app);
    app.audio.edit(|engine| {
        let deck = &engine.decks[3];
        assert!(!deck.playing && deck.grid.is_some());
        assert_eq!(deck.track.as_ref().unwrap().key.as_deref(), Some("Gm"));
    });
    let keep = app.library.rows[0].clone();
    app.analyze_rows(
        [0],
        Options {
            replace_tempo: true,
            replace_key: true,
            ..Default::default()
        },
    );
    assert!(!app.analyzing());
    assert!(std::sync::Arc::ptr_eq(&app.library.rows[0], &keep));
    app.change_grid(
        3,
        studio::timing::Timing {
            fixed: Some(130.),
            ..Default::default()
        },
    );
    assert!(!app.library.rows[0].batch_grid);
}

#[test]
fn selective_analysis_yields_to_edits_cancellation_and_loads() {
    let (_set, mut app) = Set::build("analysis-ownership");
    let opts = Options {
        key: false,
        replace_tempo: true,
        range: grid::BpmRange { min: 55, max: 65 },
        ..Default::default()
    };
    app.analyze_rows([0, 0, 1, 2], opts);
    assert_eq!(app.queued(), 3);
    app.tick();
    app.library.edit_row(0).timing.fixed = Some(108.);
    app.library.edit_row(1).grid_locked = true;
    settle(&mut app);
    assert_eq!(app.library.rows[0].timing.fixed, Some(108.));
    assert!(
        app.library.rows[..2]
            .iter()
            .all(|row| row.overview.is_empty())
    );
    assert!((app.library.rows[2].timing.fixed.unwrap() - 60.).abs() < 0.1);
    app.analyze_rows(
        [3],
        Options {
            tempo: false,
            ..Default::default()
        },
    );
    app.tick();
    app.cancel_preparation();
    app.analyze_rows(
        [3],
        Options {
            tempo: false,
            ..Default::default()
        },
    );
    app.tick();
    assert!(app.analyzing());
    app.request(3, 2);
    settle(&mut app);
    assert!(!app.analyzing() && !app.audible);
    assert_eq!(app.loaded[2].as_ref(), Some(&app.library.rows[3].path));
    app.audio.edit(|e| {
        assert!(!e.decks[2].playing);
        assert!(
            e.decks[2].grid.is_some(),
            "a partial decode supplied the deck"
        );
    });
}

#[test]
fn import_analysis_settings_keep_previews_and_loads() {
    let (set, mut app) = Set::build("import-fields");
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, label| click_label(app, &ctx, label);
    click(&mut app, "Library ▾");
    click(&mut app, "Analyze…");
    click(&mut app, "BPM and beat grid");
    click(&mut app, "Replace saved key");
    click(&mut app, "Save import fields");
    assert!(!app.library.import_analysis.tempo && app.library.import_analysis.key);
    assert!(!app.library.import_analysis.fields().replace_key);
    click(&mut app, "Library ▾");
    click(&mut app, "Analyze on import");
    assert!(!app.library.import_analysis.enabled);
    drop(app);
    let mut app = set.open();
    assert!(!app.library.import_analysis.enabled && !app.library.import_analysis.tempo);
    let path = set.0.join("set-a.wav");
    app.import(vec![path.clone()], false);
    settle(&mut app);
    let row = &app.library.rows[0];
    assert!(row.key.is_none() && row.bpm.is_none() && row.timing.fixed.is_none());
    assert!(!row.overview.is_empty());
    let other = set.0.join("set-b.wav");
    app.import(vec![other], false);
    app.tick();
    app.request(1, 1);
    settle(&mut app);
    assert!(
        app.audio
            .edit(|e| e.decks[1].grid.is_some() && !e.decks[1].playing)
    );
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes, fixture_wav());
}

#[test]
fn selective_key_result_replaces_only_with_permission() {
    let (set, mut app) = Set::build("key-selection");
    let mut wav = fixture_wav();
    for (i, pair) in wav[44..].chunks_exact_mut(2).enumerate() {
        let t = std::f64::consts::TAU * i as f64 / 8000.;
        let level = [261.626, 329.628, 391.995]
            .iter()
            .map(|hz| (t * hz).sin())
            .sum::<f64>();
        pair.copy_from_slice(&((level * 7000.) as i16).to_le_bytes());
    }
    fs::write(set.0.join("set-a.wav"), wav).unwrap();
    app.library.edit_row(0).key = Some("Gm".into());
    let mut options = Options {
        tempo: false,
        ..Default::default()
    };
    app.analyze_rows([0], options);
    assert!(!app.analyzing());
    assert_eq!(app.library.rows[0].key.as_deref(), Some("Gm"));
    options.replace_key = true;
    app.analyze_rows([0], options);
    settle(&mut app);
    assert_eq!(
        app.library.rows[0].key.as_deref(),
        Some("C"),
        "{}",
        app.message
    );
    assert_eq!(app.library.rows[0].bpm, None);
    drop(app);
    assert_eq!(set.open().library.rows[0].key.as_deref(), Some("C"));
}

#[test]
fn manual_key_edit_survives_batch_and_reaches_the_deck() {
    let (set, mut app) = Set::build("manual-key");
    let ctx = Context::default();
    view::style(&ctx);
    details::open(&mut app, &ctx, "set-a");
    let label = text_position(&mut app, &ctx, "Musical key");
    click(&mut app, &ctx, label.x + 101., label.y);
    frame(&mut app, &ctx, vec![Event::Text("13A".into())]);
    click_label(&mut app, &ctx, "Save");
    assert!(app.library.rows[0].key.is_none());
    click_label(&mut app, &ctx, "Clear key");
    click(&mut app, &ctx, label.x + 101., label.y);
    frame(&mut app, &ctx, vec![Event::Text("8A".into())]);
    click_label(&mut app, &ctx, "Save");
    assert!(app.library.rows[0].manual_key);
    app.analyze_rows(
        [0],
        Options {
            tempo: false,
            replace_key: true,
            ..Default::default()
        },
    );
    assert!(!app.analyzing());
    drop(app);
    let mut app = set.open();
    assert_eq!(app.library.rows[0].key.as_deref(), Some("8A"));
    app.request(0, 2);
    settle(&mut app);
    assert!(!app.can_edit_key(0));
    app.audio.edit(|e| {
        assert_eq!(
            e.decks[2].track.as_ref().unwrap().key.as_deref(),
            Some("8A")
        )
    });
    app.unload(2);
    details::open(&mut app, &ctx, "set-a");
    click_label(&mut app, &ctx, "Clear key");
    click_label(&mut app, &ctx, "Save");
    assert!(!app.library.rows[0].manual_key && app.library.rows[0].key.is_none());
    assert_eq!(fs::read(set.0.join("set-a.wav")).unwrap(), fixture_wav());
}
