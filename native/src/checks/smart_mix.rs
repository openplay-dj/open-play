use super::*;
use library::smart::{Field, Operator, Rule, Smart};

#[test]
#[ignore = "uses four referenced local tracks in a device-free engine"]
fn smart_filter_during_muted_four_deck_mix() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .take(4)
        .collect();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(files, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.audible);
    let originals = app.loaded.clone();
    assert!(originals.iter().all(Option::is_some));
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    let mut rules = Smart::default();
    rules.rules[0].value = "80".into();
    rules.rules.push(Rule {
        field: Field::Type,
        op: Operator::Is,
        value: "mp3".into(),
    });
    let target = app.library.save_smart(None, "Peak", rules).unwrap();
    assert_eq!(app.library.crate_members(target).unwrap(), [0, 1, 2, 3]);
    let sampled = app
        .library
        .rows
        .iter()
        .filter(|r| !r.tags.genre.is_empty())
        .count();
    println!("Local tags · {sampled}/4 have genre");
    for i in 0..10_000 {
        let id = app.library.add(format!("fixture-{i:05}.mp3").into());
        app.library.edit_row(id).bpm = Some(120.);
    }
    app.mark_dirty();
    let render = |app: &mut Studio| {
        app.audio.edit(|e| {
            e.render(&mut [[0.; 2]; 512], 48000);
            e.decks.each_ref().map(|d| d.fraction())
        })
    };
    app.audio.edit(|engine| {
        for d in &mut engine.decks {
            d.toggle();
        }
        for d in 1..4 {
            engine.sync(d).unwrap();
        }
    });
    let start = render(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    recovery::click_label(&mut app, &ctx, "Peak");
    text_position(&mut app, &ctx, "10004 tracks");
    app.search = "fixture-099".into();
    text_position(&mut app, &ctx, "100 tracks");
    app.library.edit_row(9904).bpm = Some(60.);
    app.mark_row(9904, false);
    let began = Instant::now();
    frame(&mut app, &ctx, vec![]);
    println!(
        "Changed membership · filtered offscreen frame {:?}",
        began.elapsed()
    );
    text_position(&mut app, &ctx, "99 tracks");
    app.search.clear();
    text_position(&mut app, &ctx, "10003 tracks");
    assert_eq!(originals, app.loaded);
    assert!(
        render(&mut app)
            .iter()
            .zip(start)
            .all(|(end, prior)| *end > prior)
    );
    app.stop_all();
}
