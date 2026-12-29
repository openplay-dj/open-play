use super::*;
pub(super) fn panel(ctx: &Context, app: &mut Studio, s: &Snapshot) {
    let Some(d) = app.pads else { return };
    let mut open = true;
    Window::new(format!("Deck {}  ·  Performance", NAMES[d]))
        .open(&mut open)
        .default_size(vec2(720., 390.))
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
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
    if !open {
        app.pads = None;
        roll::release_stale(ctx, app);
    }
}

fn cue_and_key(ui: &mut Ui, app: &mut Studio, d: usize, s: &Snapshot) {
    quantize::deck(ui, app, s, d);
    if pitch_play::mode(ui, app, d) {
        pitch_play::pads(ui, app, d, &s.decks[d]);
    } else {
        hot_cues(ui, app, d);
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
        if !s.decks[d].playing {
            self::double_button(ui, app, d);
        }
        let unload = ui.add_enabled(!s.decks[d].playing, Button::new("Unload"));
        if replacement_clicked(app, d, unload) {
            app.unload(d);
        }
    });
}

fn hot_cues(ui: &mut Ui, app: &mut Studio, d: usize) {
    let cues = app
        .timing_row(d)
        .map(|i| app.library.rows[i].cues)
        .unwrap_or_default();
    Grid::new(("cues", d, app.deck_epoch[d]))
        .spacing(vec2(5., 5.))
        .show(ui, |ui| {
            for (pad, cue) in cues.into_iter().enumerate() {
                let name = char::from(b'A' + pad as u8);
                let label = cue.map_or_else(
                    || format!("{name}   +"),
                    |at| format!("{name}\n{}", time(at)),
                );
                let color = if cue.is_some() { BLUE } else { CTRL };
                let active = pitch_play::active_pad(app, d, pad);
                let button = ui.add_sized([74., 45.], Button::new(label).fill(color).selected(active))
                    .on_hover_text("Hold to preview or jump. Shift-click clears. A jump releases Sync unless Slip is active during playback.");
                pitch_play::handle_pad(&button, app, d, pad, None);
                if cue.is_some() {
                    button.context_menu(|ui| {
                        if ui.button("Play from cue").clicked() {
                            app.hotcue(d, pad, false);
                            ui.close();
                        }
                    });
                }
                if pad % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    ui.small("Press to set or hold to preview. Shift-click clears.");
    ui.small("Space keeps playing. Right-click for direct play.");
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
            if ui.button("In").clicked() {
                app.edit_loop(d, crate::engine::Deck::loop_in);
            }
            if ui
                .add_enabled(s.loop_in.is_some(), Button::new("Out"))
                .clicked()
            {
                app.edit_loop(d, crate::engine::Deck::loop_out);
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
    let Some(i) = app.timing_row(d) else { return };
    let slots = app.library.rows[i].loops;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (index, slot) in slots.into_iter().enumerate() {
            let button = Button::new(format!("L{}", index + 1)).fill(if slot.is_some() {
                BLUE
            } else {
                CTRL
            });
            let tip = slot.map_or_else(
                || "Save current loop".into(),
                |[a, b]| format!("Recall {a:.3}–{b:.3} s · Shift-click to clear"),
            );
            if ui
                .add_sized([34., 26.], button)
                .on_hover_text(tip)
                .clicked()
            {
                app.saved_loop(d, index, ui.input(|i| i.modifiers.shift));
            }
        }
    });
    ui.small("Save or recall a loop. Shift-click to clear.");
    ui.small("Manual loops and saved timestamps release Sync.");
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
