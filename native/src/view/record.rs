use super::*;
use crate::recording::{Source, Status};

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, s: &Snapshot, rect: Rect) {
    let mut input = app.audio.record_input;
    let status = app.audio.record_status();
    let (title, color) = match status {
        Status::Idle => ("REC".into(), INK),
        Status::Recording { seconds, .. } => {
            (format!("REC {:02}:{:02}", seconds / 60, seconds % 60), GOLD)
        }
        Status::Finishing => ("Saving".into(), GOLD),
        Status::Saved {
            warning: Some(_), ..
        } => ("Check file".into(), GOLD),
        Status::Saved { .. } => ("Saved".into(), ON),
        Status::Failed(_) => ("Failed".into(), GOLD),
    };
    let active = matches!(status, Status::Recording { .. });
    let busy = active || matches!(status, Status::Finishing);
    if busy {
        ui.ctx().request_repaint_after(Duration::from_millis(125));
    }
    let response = button(ui, rect, "record", &title, color, CTRL)
        .on_hover_text("Recording controls and file location");
    let mut start = false;
    let mut stop = false;
    Popup::menu(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(310.)
        .show(|ui| {
            ui.strong("Record stereo WAV");
            // Keep separate, stable targets when a fast stop finishes between clicks.
            ui.horizontal(|ui| {
                start = ui
                    .add_enabled(
                        !busy && !app.audio.failed(),
                        Button::new("Start recording").min_size(vec2(136., 30.)),
                    )
                    .clicked();
                stop = ui
                    .add_enabled(
                        active,
                        Button::new("Stop recording").min_size(vec2(136., 30.)),
                    )
                    .clicked();
            });
            ui.separator();
            recording_input(ui, app, &mut input, busy, active);
            match status {
                Status::Idle => {
                    ui.label("Stereo WAV · ~/Music/Open Play/Recordings");
                    ui.small("Automatically starts a new file at 2 GB.");
                }
                Status::Recording { path, .. } => {
                    if !s.decks.iter().any(|deck| deck.playing) {
                        ui.colored_label(GOLD, "All decks paused · still recording silence");
                    } else if !app.audible {
                        ui.label("Recording the mix with device output muted");
                    } else {
                        ui.label("Recording stereo mix");
                    }
                    ui.label(path.display().to_string());
                }
                Status::Finishing => {
                    ui.label("Saving the remaining audio…");
                }
                Status::Saved {
                    path,
                    frames,
                    parts,
                    warning,
                } => {
                    if let Some(warning) = warning {
                        ui.colored_label(GOLD, warning);
                    } else {
                        ui.label(format!("Saved {frames} stereo frames"));
                    }
                    if parts > 1 {
                        ui.label(format!("{parts} WAV files starting at"));
                    }
                    ui.label(path.display().to_string());
                }
                Status::Failed(error) => {
                    ui.colored_label(GOLD, error);
                }
            }
            if app.audio.failed() {
                ui.colored_label(GOLD, "Output lost. Restart Open Play before recording.");
            }
        });
    if input.db != app.audio.record_input.db && active {
        app.audio.edit(|e| {
            if let Some(tap) = &mut e.recording {
                tap.trim(input.db)
            }
        });
    }
    app.audio.record_input = input;
    if stop {
        app.audio.stop_recording();
    } else if start && let Err(error) = app.audio.start_recording() {
        app.message = error;
    }
    if start || stop {
        ui.ctx().request_repaint();
    }
}

fn recording_input(
    ui: &mut Ui,
    app: &Studio,
    input: &mut crate::recording::Input,
    busy: bool,
    active: bool,
) {
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal(|ui| {
            ui.label("Source");
            ui.selectable_value(&mut input.source, Source::Master, "Master");
            ui.selectable_value(&mut input.source, Source::Mix, "Mix · pre-master");
        });
    });
    ui.small(match input.source {
        Source::Master => "Follows the master level. Headphone cues stay private.",
        Source::Mix => {
            "Follows channel faders and crossfader. Ignores master level and headphone cues."
        }
    });
    let gain = ui.add(
        Slider::new(&mut input.db, -24.0..=12.0)
            .step_by(0.5)
            .text("Rec gain")
            .suffix(" dB"),
    );
    if gain.double_clicked() {
        input.db = 0.;
    }
    if active {
        let peak = app
            .audio
            .edit(|e| e.recording.as_mut().map_or(0., |tap| tap.take_peak()));
        let db = 20. * peak.max(0.001).log10();
        let text = if peak >= 1. {
            format!("CLIP  {db:+.1} dBFS")
        } else if peak < 0.001 {
            "Silent".into()
        } else {
            format!("{db:.1} dBFS")
        };
        ui.add(
            ProgressBar::new(((db + 60.) / 60.).clamp(0., 1.))
                .fill(if peak >= 1. { GOLD } else { BLUE })
                .text(text),
        );
    }
}

#[cfg(test)]
#[test]
fn recording_header_saves_one_muted_take_at_minimum_size() {
    use std::time::Instant;
    let dir = std::env::temp_dir().join(format!("openplay-rec-ui-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.audio.set_recording_dir(dir.clone());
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
    let find = |app: &mut Studio, name: &str| {
        draw(app, vec![]);
        draw(app, vec![])
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    let bounds = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(screen.contains_rect(bounds), "{name} outside screen");
                    Some(bounds.center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {name}"))
    };
    let click = |app: &mut Studio, pos| {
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
    for name in ["REC", "Mix · pre-master", "Start recording"] {
        let pos = find(&mut app, name);
        click(&mut app, pos);
    }
    assert!(
        matches!(app.audio.record_status(), Status::Recording { .. }),
        "{}",
        app.message
    );
    assert_eq!(app.audio.record_input.source, Source::Mix);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 256], 48000));
    let stop = find(&mut app, "Stop recording");
    click(&mut app, stop);
    let deadline = Instant::now() + Duration::from_secs(5);
    let saved = loop {
        app.tick();
        match app.audio.record_status() {
            Status::Saved {
                path,
                frames,
                warning: None,
                parts: 1,
            } => {
                assert!(frames >= 256);
                assert_eq!(path.parent(), Some(dir.as_path()));
                assert!(path.metadata().unwrap().len() > 44);
                break path.to_path_buf();
            }
            Status::Finishing if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(3))
            }
            other => panic!("Unexpected status after Stop: {other:?}"),
        }
    };
    find(&mut app, "Saved");
    click(&mut app, stop);
    assert!(matches!(app.audio.record_status(),Status::Saved{path,..} if path==saved));
    std::fs::remove_file(saved).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
