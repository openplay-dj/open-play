use super::*;
use egui::{Key, Modifiers};
use recovery::{click_label, fixture_wav, settle};
use std::fs;

fn undo(app: &mut Studio, ctx: &Context) {
    let modifiers = Modifiers::COMMAND;
    let events = [true, false].map(|pressed| Event::Key {
        key: Key::Z,
        physical_key: Some(Key::Z),
        pressed,
        repeat: false,
        modifiers,
    });
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            events: events.into(),
            modifiers,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    settle(app);
}

#[test]
fn previous_on_d_survives_missing_file_and_restores_its_own_position() {
    let dir = std::env::temp_dir().join(format!("openplay-previous-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let [old, new, away] = ["old.wav", "new.wav", "away.wav"].map(|name| dir.join(name));
    for path in [&old, &new] {
        fs::write(path, fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![old.clone(); 4], true);
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    let state = |app: &Studio| {
        app.audio.edit(|e| {
            assert!(e.decks.iter().all(|d| !d.playing));
            e.decks.each_ref().map(|d| d.position)
        })
    };
    app.audio.edit(|e| {
        e.decks[0].seek(0.125);
        e.decks[3].seek(0.375);
    });
    let before = state(&app);
    let replacement = app.library.add(new.clone());
    app.request(replacement, 3);
    settle(&mut app);
    app.audio.edit(|e| e.decks[3].seek(0.625));
    let after = state(&app);
    assert_ne!(before[3], after[3]);

    fs::rename(&old, &away).unwrap();
    // The mixer also has a D menu. The deck header is to its right.
    frame(&mut app, &ctx, vec![]);
    let header = |app: &mut Studio| {
        frame(app, &ctx, vec![])
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text() == "D  ▾" => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap()
    };
    let d = header(&mut app);
    click(&mut app, &ctx, d.x, d.y);
    assert_eq!(app.pads, Some(3));
    click_label(&mut app, &ctx, "Previous");
    settle(&mut app);
    assert!(app.failed.contains(&0), "{}", app.message);
    assert_eq!(app.loaded[3].as_ref(), Some(&new));
    assert_eq!(state(&app), after);
    assert!(app.can_previous(3));

    fs::rename(&away, &old).unwrap();
    app.set_instant_doubles(true);
    app.library.play_from_first_cue = true;
    app.library.edit_row(0).cues[0] = Some(2.);
    click_label(&mut app, &ctx, "Search tracks or type:flac");
    assert!(ctx.wants_keyboard_input());
    undo(&mut app, &ctx);
    assert_eq!(app.loaded[3].as_ref(), Some(&new));
    let d = header(&mut app);
    click(&mut app, &ctx, d.x + 65., d.y);
    undo(&mut app, &ctx);
    assert_eq!(app.loaded[3].as_ref(), Some(&old), "{}", app.message);
    assert_eq!(state(&app), before);
    assert!(!app.failed.contains(&0));
    undo(&mut app, &ctx);
    assert_eq!(app.loaded[3].as_ref(), Some(&new));
    assert_eq!(state(&app), after);
    app.unload(3);
    click_label(&mut app, &ctx, "Previous");
    settle(&mut app);
    assert_eq!(state(&app), after);
    app.audio.edit(|e| e.decks[3].toggle());
    undo(&mut app, &ctx);
    assert!(app.audio.edit(|e| e.decks[3].playing));
    assert_eq!(app.loaded[3].as_ref(), Some(&new));
    app.stop_all();
    assert!(!app.audible);
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
