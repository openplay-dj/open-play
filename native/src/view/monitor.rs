use super::*;

fn headphones(ui: &Ui, center: Pos2, color: Color32) {
    let arc = (0..=12)
        .map(|n| {
            let angle = std::f32::consts::PI * (n as f32 / 12.);
            center + vec2(angle.cos() * 6., -angle.sin() * 6.)
        })
        .collect();
    ui.painter().add(Shape::line(arc, (1.5, color)));
    for dx in [-5., 5.] {
        ui.painter().rect_filled(
            Rect::from_center_size(center + vec2(dx, 2.5), vec2(3.5, 6.)),
            1.,
            color,
        );
    }
}

fn trigger(ui: &mut Ui, rect: Rect, id: &str, label: &str, active: bool) -> Response {
    let response = ui.interact(rect, ui.id().with(id), Sense::click());
    let (fg, bg) = if active { (DARK, ON) } else { (INK, CTRL) };
    ui.painter().rect_filled(rect, 3., bg);
    if response.has_focus() || response.hovered() {
        ui.painter()
            .rect_stroke(rect, 3., (1.5, INK), StrokeKind::Inside);
    }
    let center = rect.center();
    headphones(ui, center - vec2(13., 0.), fg);
    text(
        ui,
        center + vec2(8., 0.),
        Align2::CENTER_CENTER,
        label,
        12.,
        fg,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn channel(ui: &mut Ui, app: &Studio, d: usize, area: Rect, active: bool) {
    let response = trigger(ui, area, "phones", "Cue", active);
    let name = format!("Headphone cue deck {}", NAMES[d]);
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, active, &name));
    if response
        .on_hover_text(format!("{name} · after trim and EQ, before the fader"))
        .clicked()
    {
        app.audio.edit(|e| e.decks[d].headphone = !active);
    }
}

pub(super) fn controls(ui: &mut Ui, app: &Studio, bar: Rect, s: &Snapshot) {
    let rect = r(bar.center().x + 176., bar.top() + 5., 46., 26.);
    let active = app.audible && app.cue_output && !app.audio.failed();
    let state = if active { "3–4" } else { "Off" };
    let route = if active {
        "Master 1–2 · Headphones 3–4"
    } else if !app.audible {
        "Muted · no device output"
    } else if app.audio.failed() {
        "Output disconnected"
    } else {
        "Master 1–2 · Headphones off"
    };
    let response = trigger(ui, rect, "monitor", state, active);
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, true, format!("Headphones · {route}"))
    });
    let response = response.on_hover_text(format!("Headphone mix and level · {route}"));
    Popup::menu(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(278.)
        .show(|ui| {
            ui.strong("Headphones");
            ui.label(route);
            if !active {
                ui.small(
                    "In the header audio menu, select a four-channel device and enable Headphones 3–4.",
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                let mut master = s.cue_master;
                if ui
                    .checkbox(&mut master, "Master only")
                    .on_hover_text("Monitor the master output · overrides Split and Mix")
                    .changed()
                {
                    app.audio.edit(|e| e.cue_master = master);
                }
                let mut split = s.cue_split;
                if ui
                    .checkbox(&mut split, "Split")
                    .on_hover_text("Cue left · master right")
                    .changed()
                {
                    app.audio.edit(|e| e.cue_split = split);
                }
            });
            let mut mix = s.cue_mix;
            if slider(ui, "Mix", &mut mix, 0.5) {
                app.audio.edit(|e| e.cue_mix = mix);
            }
            ui.small(if s.cue_master {
                if s.mixer.mono {
                    "Mono master · Mix and Split bypassed"
                } else {
                    "Stereo master · Mix and Split bypassed"
                }
            } else if s.cue_split {
                "Cue left · master right"
            } else {
                "Mix from cue (0%) to master (100%)."
            });
            let mut level = s.cue_level;
            if slider(ui, "Level", &mut level, 0.1) {
                app.audio.edit(|e| e.cue_level = level);
            }
        });
}

fn slider(ui: &mut Ui, label: &str, value: &mut f32, default: f32) -> bool {
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 28.));
    text(ui, row.left_center(), Align2::LEFT_CENTER, label, 13., INK);
    let track = row.shrink2(vec2(46., 0.));
    let changed = fader(ui, track, &format!("Headphone {label}"), value, default, ON);
    text(
        ui,
        row.right_center(),
        Align2::RIGHT_CENTER,
        format!("{:.0}%", *value * 100.),
        12.,
        SUB,
    );
    changed
}

#[cfg(test)]
#[test]
fn monitor_controls_keep_d_separate_at_minimum_size() {
    // The routing option alone must never open an audio device.
    let mut app = Studio::with_cue(4, None, false, true).unwrap();
    assert!(!app.audible && !app.cue_output);
    let ctx = Context::default();
    style(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(970., 700.));
    let draw = |app: &mut Studio, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    let click = |app: &mut Studio, pos: Pos2| {
        assert!(screen.contains(pos));
        for pressed in [true, false] {
            draw(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    let find = |app: &mut Studio, label: &str| {
        draw(app, vec![])
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    // The mixer is ordered C A B D. Transport CUE stays independent.
    let cue = find(&mut app, "Cue");
    click(&mut app, cue);
    app.audio.edit(|e| {
        assert_eq!(
            e.decks.each_ref().map(|d| d.headphone),
            [false, false, false, true]
        );
        assert!(e.decks.iter().all(|d| !d.playing && !d.muted));
    });
    // Follow the actual button state into the mixer, including a closed fader.
    let wav = std::env::temp_dir().join(format!("openplay-monitor-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&wav).unwrap();
    std::io::Write::write_all(&mut file, &crate::checks::recovery::fixture_wav()).unwrap();
    drop(file);
    let source = crate::media::decode(&wav);
    std::fs::remove_file(wav).unwrap();
    let source = Arc::new(source.unwrap());
    app.audio.edit(|e| {
        let d = &mut e.decks[3];
        d.load(source);
        d.gain = 0.;
        d.toggle();
        let mut master = [[0.; 2]; 256];
        let mut phones = master;
        e.render_with_cue(&mut master, &mut phones, 8000);
        assert!(master.iter().all(|x| *x == [0.; 2]));
        assert!(phones.iter().any(|x| x[0] > 0.1 && x[1] > 0.1));
        e.decks[3].pause();
    });
    let button = find(&mut app, "Off");
    click(&mut app, button);
    draw(&mut app, vec![]);
    find(&mut app, "Muted · no device output");
    let split = find(&mut app, "Split");
    click(&mut app, split);
    for name in ["Mix", "Level"] {
        let anchor = find(&mut app, name);
        click(&mut app, anchor + vec2(165., 0.));
    }
    let master = find(&mut app, "Master only");
    click(&mut app, master);
    app.audio.edit(|e| {
        assert!(e.cue_master && e.cue_split);
        assert!(e.cue_mix > 0.5 && e.cue_level > 0.5);
        assert_eq!(e.crossfade, 0.);
    });
}
