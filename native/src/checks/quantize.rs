use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn quantize_controls_snap_new_marks_only_and_persist_the_division() {
    let dir = std::env::temp_dir().join(format!("openplay-q-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let library = dir.join("state.json");
    let source = dir.join("source.wav");
    fs::write(&source, fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(library.clone()), false).unwrap();
    app.import(vec![source; 4], true);
    settle(&mut app);
    app.change_grid(
        3,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.audio.edit(|e| {
        e.decks[0].toggle();
        e.sync(1).unwrap();
        e.decks[1].toggle();
        e.decks[3].seek(0.032);
    });
    let ctx = Context::default();
    view::style(&ctx);
    let press = |app: &mut Studio, name: &str| click_label(app, &ctx, name);
    app.pads = Some(3);
    press(&mut app, "Quantize D");
    let state = |app: &Studio| app.audio.edit(|e| e.decks.each_ref().map(|d| d.quantize));
    assert_eq!(state(&app), [true, true, true, false]);
    app.hotcue(3, 0, false);
    assert_eq!(app.library.rows[0].cues[0], Some(0.32));
    press(&mut app, "1 beat");
    press(&mut app, "1/4 beat");
    assert_eq!(app.library.division, engine::Division::Quarter);
    app.pads = None;
    press(&mut app, "Q·");
    assert_eq!(state(&app), [true; 4]);
    app.hotcue(3, 1, false);
    assert_eq!(app.library.rows[0].cues[1], Some(0.375));
    press(&mut app, "Q");
    assert_eq!(state(&app), [false; 4]);
    app.hotcue(3, 1, false);
    app.audio.edit(|e| {
        assert!(e.decks[0].playing && e.decks[1].synced);
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks[3].playing);
        assert_eq!(e.decks[3].position, 3000.);
    });
    drop(app);
    let app = Studio::new(2, Some(library), false).unwrap();
    assert_eq!(app.library.rows[0].cues[0], Some(0.32));
    assert!(app.audio.edit(|e| {
        e.decks
            .iter()
            .all(|d| d.division == engine::Division::Quarter && !d.playing)
    }));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
