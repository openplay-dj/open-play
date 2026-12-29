use super::*;

pub(in crate::view) fn level_label(lufs: Option<f64>, peak: Option<f32>) -> String {
    let Some(peak) = peak else {
        return "Loudness not measured".into();
    };
    let loudness = lufs.map_or_else(
        || "No measurable loudness".into(),
        |v| format!("{v:.1} LUFS"),
    );
    let sample = if peak > 0. {
        format!("{:.1}", 20. * peak.log10())
    } else {
        "−∞".into()
    };
    format!("{loudness} · Sample peak {sample} dBFS")
}

fn track_slider(ui: &mut Ui, gain: &mut f32) -> Response {
    let before = *gain;
    let mut slider = ui
        .add(
            Slider::new(gain, -24.0..=24.0)
                // Never quantize an existing fine adjustment just by opening the popup.
                .clamping(SliderClamping::Edits)
                .step_by(0.1)
                .fixed_decimals(2)
                .suffix(" dB")
                .text("Track gain"),
        )
        .on_hover_text(
            "Arrows adjust 0.1 dB · Shift adjusts 0.01 dB. Saved for all decks using this track. Double-click to reset.",
        );
    if slider.is_pointer_button_down_on()
        && slider
            .interact_pointer_pos()
            .is_some_and(|p| p.x < slider.rect.left() + ui.spacing().slider_width)
    {
        slider.request_focus();
    }
    // Slider returns the numeric editor's ID while typing. Leave caret movement alone.
    if !slider.has_focus() || TextEdit::load_state(ui.ctx(), slider.id).is_some() {
        return slider;
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            slider.id,
            EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        )
    });
    ui.input(|input| {
        if input.pointer.any_down() {
            return;
        }
        let blocked = input
            .events
            .iter()
            .any(|e| matches!(e, Event::Ime(_) | Event::WindowFocused(false)));
        // egui applies a horizontal step regardless of modifiers. Recompute from
        // the prior gain to avoid double steps and reject system shortcuts.
        let mut next = before;
        for event in &input.events {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            let sign = match key {
                Key::ArrowUp | Key::ArrowRight => 1.,
                Key::ArrowDown | Key::ArrowLeft => -1.,
                _ => continue,
            };
            if !blocked && (modifiers.is_none() || *modifiers == Modifiers::SHIFT) {
                next = (next + sign * if modifiers.shift { 0.01 } else { 0.1 }).clamp(-24., 24.);
            }
            *gain = next;
        }
    });
    if *gain != before {
        slider.mark_changed();
    }
    slider
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, deck: usize) {
    let Some(info) = app.gain_info(deck) else {
        return;
    };
    ui.separator();
    let mut gain = info.db;
    let use_base = info.auto && info.base.is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 88.;
        let slider = track_slider(ui, &mut gain);
        let reset = if use_base {
            ui.button("Reset Auto")
                .on_hover_text("Restore the measured gain for this track")
        } else {
            ui.button("0 dB")
                .on_hover_text("Restore this track to unity gain")
        };
        if reset.clicked() || slider.double_clicked() {
            if use_base {
                app.reset_auto_gain(deck);
            } else {
                app.set_track_gain(deck, 0.);
            }
        } else if slider.changed() && gain != info.db {
            app.set_track_gain(deck, gain);
        }
    });
    ui.small(level_label(info.lufs, info.peak))
        .on_hover_text("Whole-track loudness and sample peak before track gain, trim and EQ.");
    let mut enabled = info.auto;
    let mut reference = info.reference;
    ui.horizontal(|ui| {
        ui.checkbox(&mut enabled, "Auto Gain · all decks")
            .on_hover_text(
                "Changes apply to all loaded decks. Trim and channel faders stay independent.",
            );
        let label = ui.label("Ref");
        ui.add(DragValue::new(&mut reference).range(89..=98))
            .labelled_by(label.id)
            .on_hover_text(
                "Reference 92 targets −15 LUFS. Changing it affects all decks using Auto Gain.",
            );
        ui.small(format!("{} LUFS", i16::from(reference) - 107));
    });
    if enabled != info.auto || reference != info.reference {
        app.set_auto_gain(enabled, reference);
    }
    if info.auto {
        match (info.base, info.lufs) {
            (Some(base), Some(lufs)) => {
                let target = f64::from(info.reference) - 107.;
                let limited = f64::from(base) + 0.05 < (target - lufs).min(24.);
                ui.horizontal(|ui| {
                    ui.small(format!("Auto {base:+.1} dB"));
                    if limited {
                        ui.colored_label(GOLD, "Boost limited by sample peak");
                    }
                });
            }
            _ => {
                ui.small("No measured level · using manual gain");
            }
        }
    }
}

#[cfg(test)]
#[test]
fn track_gain_arrows_are_fine_only_on_the_focused_slider() {
    let ctx = Context::default();
    crate::view::style(&ctx);
    let mut app = Studio::new(4, None, false).unwrap();
    let dir = std::env::temp_dir().join(format!("openplay-gain-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("shared.wav");
    std::fs::write(&file, crate::checks::recovery::fixture_wav()).unwrap();
    app.import(vec![file; 2], true);
    crate::checks::recovery::settle(&mut app);
    std::fs::remove_dir_all(dir).unwrap();
    let mut draw = |events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 320.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| controls(ui, &mut app, 0));
            },
        );
        let db = app.gain_info(0).unwrap().db;
        assert_eq!(db, app.gain_info(1).unwrap().db);
        db
    };
    let arrow = |key, modifiers| {
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key,
                pressed,
                physical_key: None,
                repeat: false,
                modifiers,
            })
            .collect()
    };
    assert_eq!(draw(arrow(Key::ArrowUp, Modifiers::SHIFT)), 0.);
    let pos = pos2(52., 26.);
    for pressed in [true, false] {
        draw(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    let base = draw(vec![]);
    let check = |db: f32, offset: f32| {
        assert!(
            (db - base - offset).abs() < 0.0001,
            "{db} vs {base} + {offset}"
        )
    };
    check(draw(arrow(Key::ArrowUp, Modifiers::NONE)), 0.1);
    check(draw(arrow(Key::ArrowLeft, Modifiers::SHIFT)), 0.09);
    check(draw(vec![]), 0.09);
    check(draw(arrow(Key::ArrowRight, Modifiers::COMMAND)), 0.09);
    check(draw(arrow(Key::ArrowDown, Modifiers::CTRL)), 0.09);
    check(draw(arrow(Key::ArrowRight, Modifiers::SHIFT)), 0.1);
    check(draw(arrow(Key::ArrowDown, Modifiers::NONE)), 0.);
}
