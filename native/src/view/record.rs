use super::*;
use crate::recording::Status;

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, s: &Snapshot, rect: Rect) {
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
        .on_hover_text("Record the master mix · show controls and file location");
    let mut start = false;
    let mut stop = false;
    Popup::menu(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(310.)
        .show(|ui| {
            ui.strong("Record master mix");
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
            match status {
                Status::Idle => {
                    ui.label("Stereo WAV · ~/Music/Open Play/Recordings");
                    ui.small("Records the master signal only. Headphone cues stay private.");
                }
                Status::Recording { path, .. } => {
                    if !s.decks.iter().any(|deck| deck.playing) {
                        ui.colored_label(GOLD, "All decks paused · still recording silence");
                    } else if !app.audible {
                        ui.label("Recording the mix with device output muted");
                    } else {
                        ui.label("Recording master mix");
                    }
                    ui.label(path.display().to_string());
                }
                Status::Finishing => {
                    ui.label("Saving the remaining audio…");
                }
                Status::Saved {
                    path,
                    frames,
                    warning,
                } => {
                    if let Some(warning) = warning {
                        ui.colored_label(GOLD, warning);
                    } else {
                        ui.label(format!("Saved {frames} stereo frames"));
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
    if stop {
        app.audio.stop_recording();
    } else if start && let Err(error) = app.audio.start_recording() {
        app.message = error;
    }
    if start || stop {
        ui.ctx().request_repaint();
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
    for name in ["REC", "Start recording"] {
        let pos = find(&mut app, name);
        click(&mut app, pos);
    }
    assert!(
        matches!(app.audio.record_status(), Status::Recording { .. }),
        "{}",
        app.message
    );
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
