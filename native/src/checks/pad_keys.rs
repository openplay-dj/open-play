use super::*;
use egui::{Key, Modifiers, PointerButton};
use recovery::{click_label, fixture_wav, settle};
use std::fs;

fn key(app: &mut Studio, ctx: &Context, key: Key, pressed: bool, modifiers: Modifiers) {
    let events = vec![Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    }];
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
        events,
        modifiers,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.draw(ctx));
}

fn menu(app: &mut Studio, ctx: &Context, label: &str) {
    frame(app, ctx, vec![]);
    let pos = text_position(app, ctx, label);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Secondary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn shared_pad_editor_keeps_marks_selection_and_manual_order() {
    let root = std::env::temp_dir().join(format!("openplay-pad-edit-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("shared.wav");
    let state = root.join("library.json");
    fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![path; 4], true);
    settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    let row = app.library.edit_row(0);
    row.cues[0] = Some(2.);
    row.cues[1] = Some(1.);
    row.loops[0] = Some([2., 4.]);
    let preview = row.overview.clone();
    app.pads = Some(3);
    for (pad, command, name, color) in [
        ("A\n00:02.0", "Edit cue…", "Intro", "Sky"),
        ("L1", "Edit loop…", "Bass", "Amber"),
    ] {
        menu(&mut app, &ctx, pad);
        click_label(&mut app, &ctx, command);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Text(name.into())]);
        click_label(&mut app, &ctx, color);
        click_label(&mut app, &ctx, "Save");
        let (actual, rgb) = app.library.rows[0].pad_label(pad == "L1", 0);
        assert_eq!(actual, name);
        assert!(rgb.is_some());
    }
    let color = app.library.rows[0].pad_label(false, 0).1;
    assert!(
        app.label_pad(3, false, 0, "Wrong", None, Some("NaN"))
            .is_err()
    );
    assert_eq!(app.library.rows[0].pad_label(false, 0), ("Intro", color));
    app.label_pad(3, false, 0, "Intro", color, Some("2.125"))
        .unwrap();
    app.swap_pads(3, false, 0, 4).unwrap();
    app.swap_pads(3, true, 0, 2).unwrap();
    assert_eq!(app.pitch_cue, [4; 4]);
    click_label(&mut app, &ctx, "Chronological pads");
    assert_eq!(app.cue_slots(0)[..2], [1, 4]);
    assert!(app.swap_pads(0, false, 0, 1).is_err());
    app.pitch_pad(0, 0, 0, true);
    assert_eq!(app.pitch_cue[0], 1);
    assert!(std::sync::Arc::ptr_eq(
        &app.library.rows[0].overview,
        &preview
    ));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    app.library.play_from_first_cue = true;
    app.request(0, 3);
    settle(&mut app);
    assert_eq!(
        app.audio
            .edit(|e| (e.decks[3].position, e.decks[3].playing)),
        (8000., false)
    );
    drop(app);
    let reopened = library::Library::open(Some(state)).unwrap();
    let row = &reopened.rows[0];
    assert!(reopened.chronological_pads && reopened.play_from_first_cue);
    assert_eq!(row.pad_label(false, 4).0, "Intro");
    assert_eq!(row.cues[4], Some(2.125));
    assert_eq!(row.pad_label(true, 2).0, "Bass");
    assert_eq!(row.loops[2], Some([2., 4.]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn number_holds_overlap_latch_and_delete_only_on_deliberate_chord() {
    let path = std::env::temp_dir().join(format!("openplay-digits-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(path).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let row = app.library.edit_row(0);
    row.cues[0] = Some(3.);
    row.cues[4] = Some(1.);
    app.label_pad(1, false, 4, "intro", Some([0, 105, 234]), None)
        .unwrap();
    let none = Modifiers::NONE;
    let down = |app: &mut Studio, k| key(app, &ctx, k, true, none);
    let up = |app: &mut Studio, k| key(app, &ctx, k, false, none);
    let playing = |app: &Studio| app.audio.edit(|e| e.decks.each_ref().map(|d| d.playing));
    down(&mut app, Key::Num1);
    down(&mut app, Key::Num0);
    assert_eq!(playing(&app), [true, true, false, false]);
    down(&mut app, Key::Num5);
    up(&mut app, Key::Num1);
    assert_eq!(playing(&app), [true, true, false, false]);
    up(&mut app, Key::Num5);
    assert_eq!(app.audio.edit(|e| e.decks[0].position), 8000.);
    down(&mut app, Key::S);
    up(&mut app, Key::S);
    up(&mut app, Key::Num0);
    assert_eq!(playing(&app), [false, true, false, false]);
    assert_eq!(app.library.history().len(), 1);
    app.stop_all();
    app.library.chronological_pads = true;
    app.library.playback_shift = true;
    down(&mut app, Key::Num1);
    up(&mut app, Key::Num1);
    assert_eq!(playing(&app), [false; 4]);
    key(&mut app, &ctx, Key::Num1, true, Modifiers::SHIFT);
    assert_eq!(playing(&app), [true, false, false, false]);
    up(&mut app, Key::Num1);
    assert_eq!(app.audio.edit(|e| e.decks[0].position), 8000.);
    key(&mut app, &ctx, Key::Num1, true, Modifiers::CTRL);
    up(&mut app, Key::Num1);
    assert_eq!(app.library.rows[0].cues[4], Some(1.));
    key(
        &mut app,
        &ctx,
        Key::Num1,
        true,
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    up(&mut app, Key::Num1);
    assert_eq!(app.library.rows[0].cues[4], None);
    assert_eq!(app.library.rows[0].pad_label(false, 4), ("", None));
    assert_eq!(app.library.rows[0].cues[0], Some(3.));
    assert_eq!(playing(&app), [false; 4]);
}
