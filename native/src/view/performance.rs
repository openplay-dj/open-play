use super::*;
mod banks;
mod pads;

pub(super) fn panel(ctx: &Context, app: &mut Studio, s: &Snapshot) {
    let Some(d) = app.pads else {
        app.show_banks = false;
        pads::dismiss(ctx);
        return;
    };
    let mut open = true;
    Window::new(format!("Deck {}  ·  Performance", NAMES[d]))
        .open(&mut open)
        .default_size(vec2(720., 390.))
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if s.decks[d].track.is_some() {
                    ui.selectable_value(&mut app.show_banks, false, "Deck controls");
                } else {
                    app.show_banks = true;
                }
                ui.selectable_value(&mut app.show_banks, true, "Scratch Banks");
                if app.show_banks {
                    ui.separator();
                    previous_button(ui, app, d, s.decks[d].playing);
                }
            });
            ui.separator();
            if app.show_banks {
                banks::panel(ui, app, d, s.decks[d].playing);
                return;
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(350.);
                    cue_and_key(ui, app, d, s);
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(350.);
                    loops(ui, app, d, &s.decks[d]);
                    ui.separator();
                    roll::pads(ui, app, d, &s.decks[d]);
                    ui.separator();
                    slip::controls(ui, app, d, &s.decks[d]);
                });
            });
        });
    if open && app.pads == Some(d) && !app.show_banks {
        pads::edit(ctx, app, d);
    } else {
        pads::dismiss(ctx);
    }
    if !open {
        app.show_banks = false;
        app.pads = None;
    }
    roll::release_stale(ctx, app);
}

fn cue_and_key(ui: &mut Ui, app: &mut Studio, d: usize, s: &Snapshot) {
    quantize::deck(ui, app, s, d);
    if pitch_play::mode(ui, app, d) {
        pitch_play::pads(ui, app, d, &s.decks[d]);
    } else {
        pads::grid(ui, app, d, false);
        ui.small("Press to set or hold to preview. Shift-click clears.");
        ui.small("Space keeps playing. Right-click to play or edit.");
    }
    ui.separator();
    ui.label("Beat jump");
    ui.horizontal(|ui| {
        for beats in [-16, -4, -1, 1, 4, 16] {
            if ui
                .add_sized([46., 28.], Button::new(format!("{beats:+}")))
                .clicked()
            {
                app.jump(d, beats);
            }
        }
    });
    ui.separator();
    pitch::controls(ui, app, d, &s.decks[d]);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        pitch::key_sync(ui, app, d, &s.decks[d]);
    });
    ui.horizontal(|ui| {
        previous_button(ui, app, d, s.decks[d].playing);
        if !s.decks[d].playing {
            self::double_button(ui, app, d);
        }
        let unload = ui.add_enabled(!s.decks[d].playing, Button::new("Unload"));
        if replacement_clicked(app, d, unload) {
            app.unload(d);
        }
    });
}

fn loops(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let Some(track) = &s.track else { return };
    let seconds = |frame: f64| frame / track.rate as f64;
    let stamp = |frame: f64| format!("{:.3}s", seconds(frame));
    let status = if let Some((a, b)) = s.region {
        format!(
            "{}{} – {}",
            if s.slip_loop { "Slip · " } else { "" },
            stamp(a),
            stamp(b)
        )
    } else if let Some(a) = s.loop_in {
        format!("In at {}", stamp(a))
    } else {
        "Set In, then Out".into()
    };
    ui.horizontal(|ui| {
        ui.label("Loop");
        if s.region.is_some() {
            if ui.button("Exit loop").clicked() {
                app.edit_loop(d, crate::engine::Deck::toggle_loop);
            }
        } else {
            if replacement_clicked(app, d, ui.button("In")) {
                app.edit_loop(d, crate::engine::Deck::loop_in);
            }
            let out = ui.add_enabled(s.loop_in.is_some(), Button::new("Out"));
            if replacement_clicked(app, d, out) {
                app.edit_loop(d, crate::engine::Deck::loop_out);
            }
        }
        if s.loop_in.is_none() && (s.manual || (s.region.is_none() && app.can_reloop(d))) {
            let reloop = ui
                .button("Reloop")
                .on_hover_text("Return to Loop In without changing Play or Pause");
            if replacement_clicked(app, d, reloop) {
                app.reloop(d);
            }
        }
        ui.small(status);
    });
    if s.region.is_some() && !s.slip_loop {
        ui.horizontal(|ui| {
            for (start, title) in [(true, "In"), (false, "Out")] {
                ui.label(title);
                for (delta, label) in [(-0.01, "−10"), (0.01, "+10")] {
                    if ui
                        .button(label)
                        .on_hover_text("Adjust milliseconds · Shift for 1 ms")
                        .clicked()
                    {
                        let step = if ui.input(|i| i.modifiers.shift) {
                            delta / 10.
                        } else {
                            delta
                        };
                        app.edit_loop(d, |deck| deck.adjust_loop(start, step));
                    }
                }
            }
            ui.small("ms");
        });
    }
    pads::grid(ui, app, d, true);
    ui.small("Save or recall · Shift-click clears · Right-click edits");
    ui.small("Manual loops and saved timestamps release Sync.");
    ui.horizontal(|ui| {
        if let Some((slot, visible)) = app.loop_save_target(d) {
            let can_save = (s.region.is_some() || app.can_reloop(d))
                && s.loop_in.is_none()
                && app.pending[d].is_none()
                && !app.held[d];
            ui.push_id(("save loop", d, app.deck_epoch[d], slot), |ui| {
                let save = Button::new(format!("Save L{}", visible + 1));
                let response = ui.add_enabled(can_save, save)
                    .on_hover_text("Save the current or last loop here. Replaces the timing and keeps the name and color.");
                if replacement_clicked(app, d, response) {
                    app.save_selected_loop(d);
                }
            });
        }
        if ui.checkbox(&mut app.library.chronological_pads, "Chronological pads")
            .on_hover_text("Show all decks’ cues and loops in time order. Turn off to restore manual order or swap slots.").changed() {
            app.mark_settings_dirty();
        }
    });
}

fn replacement_clicked(app: &mut Studio, d: usize, response: Response) -> bool {
    // A queued successor can finish decoding before the click commits on release.
    if response.enabled()
        && response.is_pointer_button_down_on()
        && response.ctx.input(|i| i.pointer.primary_down())
    {
        app.cancel_autoplay(d);
    }
    response.clicked()
}

pub(super) fn previous_button(ui: &mut Ui, app: &mut Studio, d: usize, playing: bool) {
    let reason = if playing {
        "Pause this deck first."
    } else if app.pending[d].is_some() || app.held[d] {
        "Finish loading or release Cue first."
    } else {
        "No previous track on this deck."
    };
    let enabled = !playing && app.can_previous(d);
    let response = ui
        .push_id(("previous", d, app.deck_epoch[d]), |ui| {
            ui.add_enabled(enabled, Button::new("Previous").min_size(vec2(82., 28.)))
        })
        .inner
        .on_hover_text(format!(
            "Restore the previous track on {} paused at its last position. Cmd/Ctrl+Z with menus closed.",
            NAMES[d]
        ))
        .on_disabled_hover_text(reason);
    if replacement_clicked(app, d, response) {
        app.previous(d);
    }
}

pub(super) fn double_button(ui: &mut Ui, app: &mut Studio, d: usize) {
    let Some(src) = app.double_source(d) else {
        return;
    };
    let enabled = [src, d]
        .into_iter()
        .all(|i| app.pending[i].is_none() && !app.held[i]);
    let id = ("double", src, app.deck_epoch[src], d, app.deck_epoch[d]);
    let response = ui
        .push_id(id, |ui| {
            ui.add_enabled(
                enabled,
                Button::new(format!("Double {}", NAMES[src])).min_size(vec2(86., 28.)),
            )
        })
        .inner
        .on_hover_text(format!(
            "Copy deck {} here, replacing this deck. Starts muted.",
            NAMES[src]
        ))
        .on_disabled_hover_text("Finish loading or release Cue first.");
    if replacement_clicked(app, d, response) {
        app.double(d);
    }
}
