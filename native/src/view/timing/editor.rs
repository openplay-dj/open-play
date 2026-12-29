use super::*;

pub(in crate::view) fn editor(
    ctx: &Context,
    app: &mut Studio,
    s: &Snapshot,
    input_at: std::time::Instant,
) {
    let Some((d, mut bpm)) = app.editor else {
        app.drift.clear();
        return;
    };
    let deck = &s.decks[d];
    let Some(t) = &deck.track else {
        app.editor = None;
        app.drift.clear();
        return;
    };
    let Some(i) = app.timing_row(d) else {
        app.editor = None;
        app.message = "Reload the relinked track to edit its grid.".into();
        app.drift.clear();
        return;
    };
    let timing = &app.library.rows[i].timing;
    let mut undo = false;
    let mut locked = app.library.rows[i].grid_locked;
    let mut tap = false;
    let mut open = true;
    let mut change = None;
    let mut replace_base = false;
    Window::new(format!("Beat grid  ·  {}", NAMES[d]))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let response = ui
                    .add_enabled(!locked, Button::new("Tap BPM").min_size(vec2(88., 28.)))
                    .on_hover_text(
                        "Tap the playing beat to update the original tempo at this section.",
                    );
                // Measure the beat on press so hold length does not change the tempo.
                tap = (response.is_pointer_button_down_on()
                    && ui.input(|i| i.pointer.primary_pressed()))
                    || (response.clicked()
                        && ui.input(|i| {
                            i.pointer.primary_pressed() || !i.pointer.primary_released()
                        }));
                ui.checkbox(&mut locked, "Lock beat grid");
            });
            if locked {
                ui.disable();
            }
            let rate = t.rate as f64;
            let at = deck.position / rate;
            ui.label(
                t.grid
                    .as_ref()
                    .map_or("No reliable pulse detected".into(), |g| {
                        format!(
                            "Full track  {:.2} BPM   ·   pulse strength {:.0}%",
                            g.bpm,
                            100. * g.confidence
                        )
                    }),
            );
            if let Some(seconds) = app.library.rows[i].tempo_window_seconds {
                ui.colored_label(
                    GOLD,
                    format!(
                        "Saved grid uses the first {seconds} s. Check drift later in the track."
                    ),
                );
            }
            ui.separator();
            if let Some(grid) = &deck.grid {
                ui.label(format!(
                    "{}   ·   {:.2} BPM here   ·   {:+.1} ms",
                    if !timing.markers.is_empty() {
                        "Warped"
                    } else if timing.fixed.is_some() {
                        "Fixed tempo"
                    } else {
                        "Analyzed grid"
                    },
                    grid.local_bpm(deck.position),
                    timing.shift * 1000.
                ));
                if let Some(next) = octave::controls(ui, timing, t, app.deck_epoch[d]) {
                    change = Some(next);
                }
                ui.horizontal(|ui| {
                    for (label, ms) in [
                        ("−10 ms", -10.),
                        ("−1 ms", -1.),
                        ("+1 ms", 1.),
                        ("+10 ms", 10.),
                    ] {
                        if ui.button(label).clicked() {
                            change = Some(Timing {
                                shift: timing.shift + ms / 1000.,
                                ..timing.clone()
                            });
                        }
                    }
                });
                if ui.button("Move nearest beat to playhead").clicked() {
                    let nearest = grid.frame_at(grid.beat_at(deck.position).round());
                    change = Some(Timing {
                        shift: timing.shift + at - nearest / rate,
                        ..timing.clone()
                    });
                }
            }
            ui.horizontal(|ui| {
                let caption = ui.label("New BPM");
                ui.add(
                    DragValue::new(&mut bpm)
                        .range(30.0..=300.)
                        .fixed_decimals(2)
                        .speed(0.01)
                        .suffix(" BPM"),
                )
                .labelled_by(caption.id);
                if ui.button("Set fixed grid here").clicked() {
                    replace_base = true;
                    change = Some(Timing {
                        fixed: Some(bpm),
                        anchor: at,
                        ..Default::default()
                    });
                }
            });
            ui.separator();
            if let Some(grid) = &deck.grid {
                let nearest = grid.frame_at(grid.beat_at(deck.position).round());
                ui.horizontal_wrapped(|ui| {
                    let mut add = |ui: &mut Ui, frame: f64, label: &str, hint: &str| {
                        let target = frame / rate;
                        let can_add = frame < t.samples.len() as f64 && timing.can_insert(target);
                        if ui
                            .add_enabled(can_add, Button::new(label))
                            .on_hover_text(hint)
                            .clicked()
                        {
                            change = timing.with_marker(target, bpm);
                        }
                    };
                    add(
                        ui,
                        nearest,
                        "Add warp marker",
                        "Apply New BPM from the nearest beat until the next marker.",
                    );
                    ui.label(format!("Nearest beat   {:.3} s", nearest / rate));
                    add(
                        ui,
                        deck.position,
                        "At playhead",
                        "Add a warp marker at the exact playhead position without snapping.",
                    );
                });
            }
            if !timing.markers.is_empty() {
                ui.small("Each marker sets the tempo until the next one.");
                let row_height = ui.spacing().interact_size.y;
                ScrollArea::vertical().max_height(116.).show_rows(
                    ui,
                    row_height,
                    timing.markers.len(),
                    |ui, rows| {
                        for index in rows {
                            let marker = &timing.markers[index];
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{:.3} s   ·   {:.2} BPM",
                                    marker.seconds + timing.shift,
                                    marker.bpm
                                ));
                                if ui
                                    .button("Set BPM")
                                    .on_hover_text("Apply the source tempo above to this marker")
                                    .clicked()
                                {
                                    let mut next = timing.clone();
                                    next.markers[index].bpm = bpm;
                                    change = Some(next);
                                }
                                if ui.button("Remove").clicked() {
                                    let mut next = timing.clone();
                                    next.markers.remove(index);
                                    change = Some(next);
                                }
                            });
                        }
                    },
                );
                if ui.button("Clear warp markers").clicked() {
                    change = Some(Timing {
                        markers: vec![],
                        ..timing.clone()
                    });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                undo = ui
                    .add_enabled(
                        app.library.rows[i].previous_timing.is_some(),
                        Button::new("Undo last edit"),
                    )
                    .clicked();
                if ui.button("Restore analysis").clicked() {
                    replace_base = true;
                    change = Some(Timing::default());
                }
            });
            ui.small("Affects all decks loaded with this file.");
            if locked {
                app.drift.clear();
            } else {
                ui.separator();
                if let Some(draft) = app.drift.show(
                    ui,
                    d,
                    app.deck_epoch[d],
                    t,
                    deck.grid.as_ref(),
                    deck.position,
                ) {
                    replace_base = true;
                    change = Some(draft);
                }
            }
        });
    if !open || locked != app.library.rows[i].grid_locked || undo || change.is_some() || tap {
        app.drift.clear();
    }
    if locked != app.library.rows[i].grid_locked {
        app.set_grid_lock(i, locked);
    } else if tap && let Some(value) = app.tap_bpm(d, input_at) {
        bpm = value;
    }
    app.editor = open.then_some((d, bpm));
    if undo {
        app.undo_grid(d);
    } else if let Some(edit) = change {
        if replace_base {
            app.change_grid(d, edit);
        } else {
            app.adjust_grid(d, edit);
        }
    }
}
