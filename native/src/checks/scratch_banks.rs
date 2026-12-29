use super::*;
use library::ScratchSlot;
use recovery::{click_label, fixture_wav, settle};
use std::{fs, path::PathBuf};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup(name: &str) -> (Fixture, Studio) {
    let dir = std::env::temp_dir().join(format!("openplay-bank-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = Fixture(dir);
    let [old, stab] = ["old.wav", "stab.wav"].map(|file| dir.0.join(file));
    let mut wav = fixture_wav();
    fs::write(&old, &wav).unwrap();
    wav[44..46].copy_from_slice(&0i16.to_le_bytes());
    fs::write(&stab, wav).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.cue_output);
    app.import(vec![old.clone(), old.clone(), stab, old], true);
    settle(&mut app);
    assert!(app.loaded.iter().all(Option::is_some));
    app.library.edit_row(0).cues[0] = Some(1.);
    app.library.edit_row(1).cues[..2].copy_from_slice(&[Some(0.5), Some(2.)]);
    app.library.instant_doubles = true;
    app.library.play_from_first_cue = true;
    app.audio.edit(|e| {
        e.decks[0].seek(0.125);
        e.decks[2].seek(0.5);
        e.decks[3].seek(0.375);
        e.decks[0].toggle();
        e.decks[2].toggle();
    });
    (dir, app)
}

fn state(app: &Studio) -> [(f64, bool, bool, bool); 4] {
    app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| (d.position, d.playing, d.repeat, d.key_lock))
    })
}

fn peers(app: &Studio, before: &[(f64, bool, bool, bool); 4]) {
    let now = state(app);
    assert_eq!(now[1], before[1]);
    // The muted mixer still advances A and C by the same number of frames.
    for i in [0, 2] {
        let (position, playing, repeat, lock) = now[i];
        assert!(position >= before[i].0 && playing && !repeat && !lock);
    }
    assert!(((now[2].0 - now[0].0) - (before[2].0 - before[0].0)).abs() < 0.001);
    assert!(
        app.audio
            .edit(|e| e.decks[0].rate == 1. && e.decks[2].rate == 1.)
    );
}

fn shift_load(app: &mut Studio, ctx: &Context) {
    frame(app, ctx, vec![]);
    let pos = tempo_controls::label(&frame(app, ctx, vec![]), "Load");
    let modifiers = egui::Modifiers::SHIFT;
    for pressed in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    }
}

#[test]
fn scratch_bank_ui_load_and_shift_return_on_d_override_double_and_first_cue() {
    let (_dir, mut app) = setup("panel");
    let before = state(&app);
    let original = app.loaded.clone();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let p = text_position(&mut app, &ctx, "stab");
    click(&mut app, &ctx, p.x, p.y);
    app.pads = Some(3);
    for label in [
        "Scratch Banks",
        "Bank B",
        "Assign",
        "Start",
        "Cue 2",
        "Repeat",
        "Key lock",
    ] {
        click_label(&mut app, &ctx, label);
    }
    assert_eq!(app.scratch_bank, 1);
    assert_eq!(
        app.library.scratch_banks[1][7],
        ScratchSlot {
            row: Some(1),
            cue: Some(1),
            repeat: true,
            key_lock: true,
        }
    );
    click_label(&mut app, &ctx, "Load");
    settle(&mut app);
    assert_eq!(app.loaded[3], original[2], "{}", app.message);
    let loaded = state(&app);
    assert_eq!(loaded[3], (16000., false, true, true));
    peers(&app, &before);

    app.pads = Some(3);
    if !app.show_banks {
        click_label(&mut app, &ctx, "Scratch Banks");
    }
    shift_load(&mut app, &ctx);
    settle(&mut app);
    assert_eq!(app.loaded, original, "{}", app.message);
    let restored = state(&app);
    assert_eq!(restored[3].0, 30000.);
    assert!(!restored[3].1);
    peers(&app, &before);
    assert!(!app.audible && !app.cue_output);
}

#[test]
fn scratch_bank_refused_failed_and_superseded_loads_never_apply_slot_settings() {
    let (dir, mut app) = setup("ownership");
    let original = app.loaded.clone();
    let before = state(&app);
    let slot = ScratchSlot {
        row: Some(1),
        cue: Some(1),
        repeat: true,
        key_lock: true,
    };
    app.set_scratch_slot(0, slot);
    app.trigger_scratch(0, 0, false);
    settle(&mut app);
    assert_eq!(app.loaded, original);
    assert_eq!(state(&app)[3], before[3]);
    peers(&app, &before);

    let path = dir.0.join("stab.wav");
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"invalid audio").unwrap();
    app.trigger_scratch(3, 0, false);
    settle(&mut app);
    assert!(app.failed.contains(&1), "{}", app.message);
    assert_eq!(app.loaded, original);
    assert_eq!(state(&app)[3], before[3]);
    peers(&app, &before);
    assert!(!app.can_previous(3));

    fs::write(path, bytes).unwrap();
    app.trigger_scratch(3, 0, false);
    app.tick();
    assert_eq!(app.pending[3], Some(1));
    // A normal request for the same row reuses the decode but owns the settings.
    app.request(1, 3);
    settle(&mut app);
    assert_eq!(app.loaded[3], original[2], "{}", app.message);
    let after = state(&app);
    assert_eq!(after[3], (4000., false, false, false));
    peers(&app, &before);
}

#[test]
fn scratch_bank_empty_deck_drop_assigns_before_loading() {
    let (_dir, mut app) = setup("drop");
    app.unload(3);
    let ctx = Context::default();
    view::style(&ctx);
    click_label(&mut app, &ctx, "Scratch Banks");
    assert_eq!(app.pads, Some(3));
    assert!(app.show_banks);
    playlist_drag::drag(&mut app, &ctx, "stab", "8  ·  Empty");
    assert_eq!(app.library.scratch_banks[0][7].row, Some(1));
    assert!(app.loaded[3].is_none() && app.pending[3].is_none());
    click_label(&mut app, &ctx, "Load");
    settle(&mut app);
    assert_eq!(app.loaded[3], app.loaded[2]);
    assert_eq!(state(&app)[3], (0., false, false, false));
}
