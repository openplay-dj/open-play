use super::*;
use crate::view::gain_gesture::{self, Reset};

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, s: &Snapshot, area: Rect) {
    let db = s.mixer.master_db;
    let rect = r(area.left(), area.top(), 51., area.height());
    let label = button(
        ui,
        rect,
        "master settings",
        "Master ▾",
        if db > 0. { GOLD } else { INK },
        CTRL,
    )
    .on_hover_text(format!(
        "Master volume {:.0}% · Output level {db:+.1} dB{} · Click to adjust",
        s.master * 100.,
        if s.mixer.master_headroom {
            " · 3 dB reserved"
        } else {
            ""
        }
    ));
    let mut volume = s.master;
    let rail = r(
        area.left() + 53.,
        area.top(),
        area.width() - 53.,
        area.height(),
    );
    if fader(ui, rail, "Master volume", &mut volume, 0.7, ON) {
        app.set_master(volume, db);
    }
    Popup::menu(&label)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(292.)
        .show(|ui| ui_settings(ui, app));
}

fn ui_settings(ui: &mut Ui, app: &mut Studio) {
    let mut settings = app.library.mixer.settings;
    let mut db = settings.master_db;
    let mut percent = settings.master_volume * 100.;
    ui.strong("Master output");
    ui.add(
        Slider::new(&mut percent, 0.0..=100.)
            .clamping(SliderClamping::Edits)
            .step_by(1.)
            .suffix("%")
            .text("Volume"),
    );
    let slider = ui
        .add(
            Slider::new(&mut db, -12.0..=12.0)
                .clamping(SliderClamping::Edits)
                .step_by(0.1)
                .fixed_decimals(1)
                .suffix(" dB")
                .text("Output level"),
        )
        .on_hover_text("Cmd/Ctrl-click or double-click for 0 dB · Option/Alt-click for +3 dB");
    db = match gain_gesture::action(ui, &slider) {
        Some(Reset::Unity) => 0.,
        Some(Reset::Alternate) => 3.,
        Some(Reset::Held) => settings.master_db,
        None if slider.double_clicked() => 0.,
        None => db,
    };
    if ui
        .checkbox(&mut settings.master_headroom, "Reserve 3 dB")
        .on_hover_text(
            "Lower the master by 3 dB before limiting. Volume and output level stay unchanged.",
        )
        .changed()
    {
        app.mixer_settings(settings);
    }
    ui.horizontal(|ui| {
        if ui.button("0 dB").clicked() {
            db = 0.;
        }
        if ui.button("+3 dB").clicked() {
            db = 3.;
        }
        if percent == 0. {
            ui.colored_label(GOLD, "Volume at zero");
        } else {
            let reserve = if settings.master_headroom { 3. } else { 0. };
            let total = db - reserve + 20. * (percent / 100.).log10();
            ui.label(format!("Combined {total:+.1} dB"));
        }
    });
    ui.small("Watch the master meter for clipping. Channel cue levels stay independent.");
    if percent != settings.master_volume * 100. || db != settings.master_db {
        let volume = if percent == settings.master_volume * 100. {
            settings.master_volume
        } else {
            percent / 100.
        };
        app.set_master(volume, db);
    }
}

#[test]
fn master_output_header_drag_and_shortcuts_save_final_values() {
    use std::{fs, time::Instant};
    let file = std::env::temp_dir().join(format!("openplay-master-ui-{}.json", std::process::id()));
    assert!(!file.exists());
    let ctx = Context::default();
    crate::view::style(&ctx);
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    let input = |app: &mut Studio, pos, press: Option<bool>, modifiers| {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = press {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
        }
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    let label = |frame: &FullOutput, name: &str| {
        frame
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {name}"))
    };
    let start = pos2(820., 22.);
    let end = pos2(794.5, 22.);
    input(&mut app, start, None, Modifiers::NONE);
    input(&mut app, start, Some(true), Modifiers::NONE);
    assert!(app.snapshot().master > 0.7);
    input(&mut app, end, None, Modifiers::NONE);
    let volume = app.snapshot().master;
    assert!((volume - 0.5).abs() < 0.01);
    std::thread::sleep(Duration::from_millis(270));
    input(&mut app, end, None, Modifiers::NONE);
    assert!(!file.exists());
    let frame = input(&mut app, end, Some(false), Modifiers::NONE);
    let trigger = label(&frame, "Master ▾");
    input(&mut app, trigger, Some(true), Modifiers::NONE);
    input(&mut app, trigger, Some(false), Modifiers::NONE);
    input(&mut app, trigger, None, Modifiers::NONE);
    let menu = input(&mut app, trigger, None, Modifiers::NONE);
    let rail = label(&menu, "Output level") - vec2(140., 0.);
    for (mods, db) in [
        (Modifiers::ALT, 3.),
        (Modifiers::COMMAND, 0.),
        (Modifiers::ALT, 3.),
    ] {
        input(&mut app, rail, None, Modifiers::NONE);
        input(&mut app, rail, Some(true), mods);
        assert_eq!(app.snapshot().mixer.master_db, db);
        let away = rail - vec2(170., 0.);
        input(&mut app, away, None, Modifiers::NONE);
        input(&mut app, away, Some(false), Modifiers::NONE);
        let snap = app.snapshot();
        assert_eq!((snap.master, snap.mixer.master_db), (volume, db));
    }
    assert!(!app.snapshot().mixer.master_headroom);
    let menu = input(&mut app, trigger, None, Modifiers::NONE);
    let toggle = label(&menu, "Reserve 3 dB");
    input(&mut app, toggle, None, Modifiers::NONE);
    input(&mut app, toggle, Some(true), Modifiers::NONE);
    let menu = input(&mut app, toggle, Some(false), Modifiers::NONE);
    assert!(app.snapshot().mixer.master_headroom);
    label(&menu, &format!("Combined {:+.1} dB", 20. * volume.log10()));
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.saving() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let restored = Studio::new(4, Some(file.clone()), false)
        .unwrap()
        .snapshot();
    assert_eq!((restored.master, restored.mixer.master_db), (volume, 3.));
    assert!(restored.mixer.master_headroom);
    fs::remove_file(file).unwrap();
}
