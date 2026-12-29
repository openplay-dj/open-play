use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn crate_picker_moves_confirms_and_keeps_music_on_disk() {
    let root = std::env::temp_dir().join(format!("openplay-manage-crate-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("state.json");
    let track = root.join("intro.wav");
    let bytes = fixture_wav();
    fs::write(&track, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let target = app.library.create_crate("Opening").unwrap();
    app.library.create_crate("Middle").unwrap();
    app.library.create_crate("Closing").unwrap();
    app.import_drop(vec![track.clone()], studio::Destination::Existing(target));
    assert!(
        app.edit_crate_order(target, studio::CrateEdit::MoveTo(1))
            .is_err()
    );
    assert!(
        app.edit_crate_order(target, studio::CrateEdit::Remove)
            .is_err()
    );
    settle(&mut app);
    assert_eq!(app.library.crates()[0].tracks, [0]);
    app.request(0, 3);
    settle(&mut app);
    app.act(3, engine::Deck::toggle);
    let ctx = Context::default();
    view::style(&ctx);
    let hit = |app: &mut Studio, label: &str| click_label(app, &ctx, label);
    hit(&mut app, "Opening");
    hit(&mut app, "▾");
    hit(&mut app, "Move down");
    assert_eq!(app.library.crates()[1].name, "Opening");
    hit(&mut app, "▾");
    hit(&mut app, "Remove…");
    hit(&mut app, "Cancel");
    assert_eq!(app.library.crates().len(), 3);
    hit(&mut app, "▾");
    hit(&mut app, "Closing · 0");
    hit(&mut app, "▾");
    hit(&mut app, "Move up");
    hit(&mut app, "▾");
    hit(&mut app, "Move up");
    assert_eq!(app.library.crates()[0].name, "Closing");
    hit(&mut app, "▾");
    hit(&mut app, "Opening · 1");
    hit(&mut app, "▾");
    hit(&mut app, "Remove…");
    hit(&mut app, "Remove crate");
    assert!(app.audio.edit(|e| e.decks[3].playing));
    assert_eq!(app.loaded[3].as_ref(), Some(&track));
    text_position(&mut app, &ctx, "intro");
    app.stop_all();
    drop(app);
    let saved = library::Library::open(Some(file)).unwrap();
    assert_eq!(saved.crates().len(), 2);
    assert_eq!(saved.crates()[0].name, "Closing");
    assert_eq!(saved.crates()[1].name, "Middle");
    assert_eq!(saved.index(&track), Some(0));
    assert!(!saved.rows[0].overview.is_empty());
    assert_eq!(fs::read(track).unwrap(), bytes);
    fs::remove_dir_all(root).unwrap();
}
