use super::*;
use crate::library::Row;

fn slot_name(loops: bool, slot: usize) -> String {
    if loops {
        format!("L{}", slot + 1)
    } else {
        char::from(b'A' + slot as u8).to_string()
    }
}

fn caption(ui: &Ui, slot: &str, name: &str) -> String {
    if name.is_empty() {
        return slot.to_owned();
    }
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        format!("{slot} · {name}"),
        TextStyle::Button.resolve(ui.style()),
        INK,
    );
    job.wrap.max_width = 65.;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter()
        .layout_job(job)
        .rows
        .first()
        .map_or_else(|| slot.to_owned(), |line| line.row.text())
}

fn pad_button(text: String, color: Option<[u8; 3]>, saved: bool) -> Button<'static> {
    let fill = match color {
        Some([r, g, b]) => Color32::from_rgb(r, g, b),
        None if saved => BLUE,
        None => CTRL,
    };
    let rgb = Rgba::from(fill);
    let light = 0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b();
    let ink = if light > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    Button::new(RichText::new(text).color(ink)).fill(fill)
}

pub(super) fn grid(ui: &mut Ui, app: &mut Studio, d: usize, loops: bool) {
    let Some(i) = app.timing_row(d) else { return };
    let row = app.library.rows[i].clone();
    let order = row.pad_order(loops, app.library.chronological_pads);
    Grid::new(("saved pads", loops, d, app.deck_epoch[d], order))
        .spacing(vec2(5., 5.))
        .show(ui, |ui| {
            for (visible, slot) in order.into_iter().enumerate() {
                let key = slot_name(loops, visible);
                let (name, color) = row.pad_label(loops, slot);
                let title = caption(ui, &key, name);
                let mark = if loops {
                    row.loops[slot]
                } else {
                    row.cues[slot].map(|at| [at, at])
                };
                let (text, help) = contents(title, loops, mark);
                let active = !loops && pitch_play::active_pad(app, d, slot);
                let button = pad_button(text, color, mark.is_some()).selected(active);
                let tip = if name.is_empty() {
                    help
                } else {
                    format!("{name}\n{help}")
                };
                let response = ui
                    .add_sized([80., if loops { 28. } else { 45. }], button)
                    .on_hover_text(tip);
                if loops {
                    if replacement_clicked(app, d, response.clone()) {
                        app.saved_loop(d, slot, ui.input(|i| i.modifiers.shift));
                    }
                } else {
                    pitch_play::handle_pad(&response, app, d, slot, None);
                }
                if mark.is_some() {
                    response.context_menu(|ui| menu(ui, app, d, loops, slot, &key, &response));
                }
                if visible % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}

fn contents(title: String, loops: bool, mark: Option<[f64; 2]>) -> (String, String) {
    match (loops, mark) {
        (true, Some([a,b])) => (title, format!("Recall {a:.3}–{b:.3} s · Shift-click to clear")),
        (true, None) => (title, "Save current or last loop".to_owned()),
        (false, Some([a,_])) => (format!("{title}\n{}",time(a)), "Hold to preview or jump. Shift-click clears. A jump releases Sync unless Slip is active during playback.".to_owned()),
        (false,None) => (format!("{title}   +"), "Set a hot cue".to_owned()),
    }
}

#[derive(Clone)]
struct Draft {
    epoch: u64,
    deck: usize,
    original: Arc<Row>,
    loops: bool,
    slot: usize,
    key: String,
    name: String,
    position: Option<String>,
    color: Option<[u8; 3]>,
    focus: bool,
    opener: Id,
    error: String,
}

fn id() -> Id {
    Id::new("performance pad label")
}

fn menu(
    ui: &mut Ui,
    app: &mut Studio,
    d: usize,
    loops: bool,
    slot: usize,
    key: &str,
    response: &Response,
) {
    if !loops && ui.button("Play from cue").clicked() {
        app.hotcue(d, slot, false);
        ui.close();
    }
    if ui
        .button(if loops { "Edit loop…" } else { "Edit cue…" })
        .clicked()
        && let Some(i) = app.timing_row(d)
    {
        let row = &app.library.rows[i];
        let (name, color) = row.pad_label(loops, slot);
        let draft = Draft {
            epoch: app.deck_epoch[d],
            deck: d,
            original: row.clone(),
            loops,
            slot,
            key: key.into(),
            name: name.into(),
            position: row.cues[slot].filter(|_| !loops).map(|t| t.to_string()),
            color,
            focus: true,
            opener: response.id,
            error: String::new(),
        };
        ui.data_mut(|data| data.insert_temp(id(), draft));
        ui.close();
    }
    if !app.library.chronological_pads {
        ui.menu_button("Swap with", |ui| {
            for target in 0..8 {
                if target != slot && ui.button(slot_name(loops, target)).clicked() {
                    if let Err(e) = app.swap_pads(d, loops, slot, target) {
                        app.message = e;
                    }
                    ui.close();
                }
            }
        });
    } else {
        ui.weak("Turn off Chronological pads to swap.");
    }
}

pub(super) fn dismiss(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Draft>(id()));
}

pub(super) fn edit(ctx: &Context, app: &mut Studio, d: usize) {
    let Some(mut draft) = ctx.data(|data| data.get_temp::<Draft>(id())) else {
        return;
    };
    let slot = draft.slot;
    let loops = draft.loops;
    let current = app.timing_row(d).map(|i| &app.library.rows[i]);
    let valid = d == draft.deck
        && app.deck_epoch[d] == draft.epoch
        && app.pending[d].is_none()
        && current.is_some_and(|row| {
            row.pad_label(loops, slot) == draft.original.pad_label(loops, slot)
                && if loops {
                    row.loops[slot] == draft.original.loops[slot]
                } else {
                    row.cues[slot] == draft.original.cues[slot]
                }
        });
    let modal = Modal::new(id()).show(ctx, |ui| {
        ui.set_width(340.);
        if !valid {
            ui.label("The track or pad changed. Reopen it to edit.");
            return ui.button("Close").clicked();
        }
        let kind = if loops { "Loop" } else { "Cue" };
        ui.heading(format!("Deck {} · {kind} {}", NAMES[d], draft.key));
        let label = ui.label("Name");
        let input = ui
            .add(
                TextEdit::singleline(&mut draft.name)
                    .id(id().with("name"))
                    .char_limit(40)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(label.id);
        if draft.focus {
            input.request_focus();
            draft.focus = false;
        }
        if let Some(position) = &mut draft.position {
            let label = ui.label("Position (seconds)");
            ui.text_edit_singleline(position).labelled_by(label.id);
        }
        ui.label("Color");
        ui.horizontal(|ui| {
            for (title, c) in ["Amber", "Sky", "Violet", "Mint"].into_iter().zip(CHANNEL) {
                let [r, g, b, _] = c.to_array();
                let color = Some([r, g, b]);
                if ui.add(pad_button(title.to_owned(), color, true)).clicked() {
                    draft.color = color;
                }
            }
        });
        ui.horizontal(|ui| {
            let [r, g, b, _] = BLUE.to_array();
            let mut custom = draft.color.unwrap_or([r, g, b]);
            if ui
                .color_edit_button_srgb(&mut custom)
                .on_hover_text("Custom color")
                .changed()
            {
                draft.color = Some(custom);
            }
            ui.monospace(format!(
                "#{:02X}{:02X}{:02X}",
                custom[0], custom[1], custom[2]
            ));
            if ui.button("Default").clicked() {
                draft.color = None;
            }
        });
        ui.separator();
        if !draft.error.is_empty() {
            ui.colored_label(GOLD, &draft.error);
        }
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                match app.label_pad(
                    d,
                    loops,
                    slot,
                    &draft.name,
                    draft.color,
                    draft.position.as_deref(),
                ) {
                    Ok(()) => return true,
                    Err(e) => draft.error = e,
                }
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if modal.inner || modal.should_close() {
        dismiss(ctx);
        ctx.memory_mut(|m| m.request_focus(draft.opener));
    } else {
        ctx.data_mut(|data| data.insert_temp(id(), draft));
    }
}
