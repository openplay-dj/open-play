use super::*;
use egui::{Key, Modifiers};
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn metadata_click_selects_matching_song_for_keyboard_load() {
    let dir = std::env::temp_dir().join(format!("openplay-song-cell-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let paths = ["mix-zulu", "skip", "mix-alpha"].map(|s| dir.join(format!("{s}.wav")));
    for file in &paths {
        fs::write(file, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths.to_vec(), false);
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    app.search = "mix".into();
    click_label(&mut app, &ctx, "TRACK");
    click_label(&mut app, &ctx, "mix-alpha");
    let alpha = text_position(&mut app, &ctx, "mix-alpha");
    let zulu = text_position(&mut app, &ctx, "mix-zulu");
    assert!(alpha.y < zulu.y);
    let length = text_position(&mut app, &ctx, "LENGTH");
    click(&mut app, &ctx, length.x, zulu.y);
    let events = [true, false].map(|pressed| Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    });
    frame(&mut app, &ctx, events.into());
    settle(&mut app);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    assert!(app.loaded[0].is_none());
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert!(!app.audible);
}
