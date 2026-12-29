use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn smart_editor_four_decks_frozen_refresh_and_restart() {
    let path = std::env::temp_dir().join(format!("openplay-smart-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let file = scratch.0.join("library.json");
    let audio = scratch.0.join("intro.wav");
    let bytes = fixture_wav();
    fs::write(&audio, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![audio.clone(); 4], true);
    settle(&mut app);
    for d in 0..4 {
        app.act(d, engine::Deck::toggle);
    }
    let late = app.library.add(scratch.0.join("late.wav"));
    for (i, bpm, artist) in [(0, 132., "Other"), (late, 111., "Duo")] {
        let row = app.library.edit_row(i);
        row.bpm = Some(bpm);
        row.tags.artist = artist.to_owned();
    }
    app.mark_dirty();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    hit(&mut app, "Library ▾");
    hit(&mut app, "New smart crate…");
    hit(&mut app, "Add rule");
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("duo".into())]);
    hit(&mut app, "Create crate");
    let smart = app.library.crates().first().expect("new smart crate");
    assert_eq!(smart.smart.as_ref().unwrap().rules.len(), 2);
    assert!(app.library.crate_members(0).unwrap().is_empty());
    text_position(
        &mut app,
        &ctx,
        "No tracks in this smart crate. Open Rules to review or refresh it.",
    );
    hit(&mut app, "Rules");
    hit(&mut app, "Any rule");
    hit(&mut app, "Save crate");
    assert_eq!(app.library.crate_members(0).unwrap(), [0, late]);
    app.search = "intro".into();
    hit(&mut app, "Rules");
    hit(&mut app, "Live update");
    hit(&mut app, "Refresh membership");
    assert_eq!(app.library.crates()[0].tracks, [0, late]);
    app.library.edit_row(0).bpm = Some(100.);
    app.mark_row(0, false);
    text_position(&mut app, &ctx, "intro");
    hit(&mut app, "Rules");
    hit(&mut app, "Refresh membership");
    assert_eq!(app.library.crate_members(0).unwrap(), [late]);
    assert_eq!(app.search, "intro");
    app.search.clear();
    hit(&mut app, "Rules");
    hit(&mut app, "Remove");
    hit(&mut app, "Cancel");
    assert_eq!(
        app.library.crates()[0].smart.as_ref().unwrap().rules.len(),
        2
    );
    assert!(app.library.toggle_member(0, 0).is_err());
    assert!(app.library.append_tracks(0, vec![0]).is_err());
    let parent = app.library.create_crate("Manual").unwrap();
    app.library.set_parent(0, Some(parent)).unwrap();
    assert!(app.library.crate_members(parent).unwrap().is_empty());
    app.mark_dirty();
    assert!(!app.audible);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| d.playing)));
    app.stop_all();
    drop(app);
    let app = Studio::new(4, Some(file.clone()), false).unwrap();
    assert_eq!(app.library.crate_members(0).unwrap(), [late]);
    assert!(app.library.crate_members(parent).unwrap().is_empty());
    assert!(!app.library.rows[0].overview.is_empty());
    assert_eq!(fs::read(&audio).unwrap(), bytes);
    let mut saved = serde_json::to_value(&app.library).unwrap();
    saved["crates"][0]["smart"]["rules"] = serde_json::json!([]);
    let bad = scratch.0.join("invalid.json");
    fs::write(&bad, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(library::Library::read_backup(&bad).is_err());
    assert_eq!(app.library.crate_members(0).unwrap(), [late]);
}

#[test]
fn live_crate_survives_detail_edits_refresh_and_restart() {
    use library::smart::{Field, Operator, Rule, Smart};
    let path = std::env::temp_dir().join(format!("openplay-live-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let file = scratch.0.join("library.json");
    let audio = scratch.0.join("live-song.wav");
    let bytes = fixture_wav();
    fs::write(&audio, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![audio.clone()], true);
    settle(&mut app);
    let smart = Smart {
        rules: vec![
            Rule {
                field: Field::Genre,
                op: Operator::Is,
                value: "house".into(),
            },
            Rule {
                field: Field::Whitelabel,
                op: Operator::Is,
                value: "Promo".into(),
            },
            Rule {
                field: Field::RatingEmoji,
                op: Operator::Is,
                value: "★".into(),
            },
        ],
        ..Default::default()
    };
    let i = app.library.save_smart(None, "Promos", smart).unwrap();
    app.mark_dirty();
    let ctx = Context::default();
    view::style(&ctx);
    assert!(app.library.crate_members(i).unwrap().is_empty());
    details::open(&mut app, &ctx, "live-song");
    click_label(&mut app, &ctx, "More tags");
    for (label, value) in [
        ("Library genre", "House"),
        ("Rating Emoji", "★"),
        ("Whitelabel", "Promo"),
    ] {
        let at = text_position(&mut app, &ctx, label);
        click(&mut app, &ctx, at.x, at.y + 23.);
        frame(&mut app, &ctx, vec![Event::Text(value.into())]);
    }
    click_label(&mut app, &ctx, "Save");
    click_label(&mut app, &ctx, "Promos");
    text_position(&mut app, &ctx, "live-song");
    assert_eq!(app.library.crate_members(i).unwrap(), [0]);
    app.request(0, 3);
    settle(&mut app);
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    assert_eq!(app.library.crate_members(i).unwrap(), [0]);
    let backup = scratch.0.join("live.json");
    app.library.export_backup(&backup).unwrap();
    let saved = library::Library::read_backup(&backup).unwrap();
    assert_eq!(saved.crate_members(i).unwrap(), [0]);
    assert!(saved.rows[0].added.is_some());
    assert_eq!(saved.rows[0].tags.genre(), "House");
    assert!(saved.rows[0].tags.genre.is_empty());
    let ctx = Context::default();
    view::style(&ctx);
    click_label(&mut app, &ctx, "Promos");
    details::open(&mut app, &ctx, "live-song");
    click_label(&mut app, &ctx, "More tags");
    let at = text_position(&mut app, &ctx, "Whitelabel");
    click(&mut app, &ctx, at.x, at.y + 23.);
    frame(&mut app, &ctx, vec![Event::Text("x".into())]);
    click_label(&mut app, &ctx, "Save");
    text_position(
        &mut app,
        &ctx,
        "No tracks in this smart crate. Open Rules to review or refresh it.",
    );
    assert!(app.library.crate_members(i).unwrap().is_empty());
    assert_eq!(fs::read(audio).unwrap(), bytes);
}

#[test]
fn smart_and_all_tracks_share_sort_without_reordering_manual_crates() {
    let mut app = Studio::new(4, None, false).unwrap();
    let manual = app.library.create_crate("Set").unwrap();
    for title in ["zed", "alfa", "mid"] {
        let i = app.library.add(format!("{title}.wav").into());
        app.library.edit_row(i).bpm = Some(128.);
        app.library.toggle_member(manual, i).unwrap();
    }
    app.library
        .save_smart(None, "Fast", Default::default())
        .unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    let before = |app: &mut Studio, a, b| {
        assert!(
            text_position(app, &ctx, a).y < text_position(app, &ctx, b).y,
            "{a} should precede {b}"
        )
    };
    hit(&mut app, "TRACK");
    before(&mut app, "alfa", "zed");
    hit(&mut app, "Set");
    before(&mut app, "zed", "alfa");
    hit(&mut app, "TRACK");
    hit(&mut app, "TRACK ↑");
    before(&mut app, "mid", "alfa");
    hit(&mut app, "Prepare");
    hit(&mut app, "Set");
    before(&mut app, "alfa", "mid");
    app.search = "zed".into();
    hit(&mut app, "▾");
    hit(&mut app, "Fast · Live");
    assert!(app.search.is_empty());
    before(&mut app, "alfa", "mid");
    hit(&mut app, "TRACK ↑");
    hit(&mut app, "All tracks");
    before(&mut app, "zed", "mid");
    assert_eq!(app.library.crates()[manual].tracks, [0, 1, 2]);
}
