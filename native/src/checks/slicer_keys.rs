use super::*;
use egui::{Key, Modifiers};

#[test]
fn slicer_keys_retrigger_and_transfer_without_stale_releases() {
    let path = std::env::temp_dir().join(format!("openplay-slice-key-{}.wav", std::process::id()));
    std::fs::write(&path, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.change_grid(
        3,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    recovery::click_label(&mut app, &ctx, "Slicer");
    recovery::click_label(&mut app, &ctx, "Slice 2");
    let key = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    let space = |down| key(Key::Space, down, Modifiers::NONE);
    let enter = |down| key(Key::Enter, down, Modifiers::SHIFT);
    let held = |app: &Studio| {
        app.audio.edit(|e| {
            assert!(e.decks.iter().all(|d| !d.playing && d.position == 0.));
            assert!(e.decks[..3].iter().all(|d| !d.rolling()));
            e.decks[3].slicing()
        })
    };
    frame(&mut app, &ctx, vec![space(true)]);
    assert!(held(&app), "Space starts the focused slice");
    frame(&mut app, &ctx, vec![space(false), space(true)]);
    assert!(held(&app), "a new down after release owns the slice");
    frame(&mut app, &ctx, vec![enter(true)]);
    frame(&mut app, &ctx, vec![space(false)]);
    assert!(held(&app), "old keyup must leave Enter in charge");
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Enter, false, Modifiers::NONE)],
    );
    assert!(!held(&app));
    frame(&mut app, &ctx, vec![space(true), enter(true)]);
    frame(&mut app, &ctx, vec![enter(false)]);
    assert!(!held(&app), "do not fall back to Space");
    frame(
        &mut app,
        &ctx,
        vec![
            space(false),
            space(true),
            space(false),
            key(Key::Space, true, Modifiers::CTRL),
        ],
    );
    assert!(!held(&app), "modified re-press is not a new audition");
    frame(&mut app, &ctx, vec![space(false)]);
    let output = frame(&mut app, &ctx, vec![space(true)]);
    let pad = tempo_controls::label(&output, "Slice 3");
    pointer(&mut app, &ctx, pad.x, pad.y, true);
    frame(&mut app, &ctx, vec![space(false)]);
    assert!(held(&app), "the pointer on Slice 3 now owns the deck");
    pointer(&mut app, &ctx, pad.x, pad.y, false);
    assert!(!held(&app));
}
