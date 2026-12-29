use super::*;
pub(super) fn panel(ctx: &Context, app: &mut Studio, s: &Snapshot) {
    let Some(d) = app.pads else { return };
    let mut open = true;
    Window::new(format!("Deck {}  ·  Performance", NAMES[d]))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            let cues = app
                .timing_row(d)
                .map(|i| app.library.rows[i].cues)
                .unwrap_or_default();
            ui.label("Hot cues");
            Grid::new(("cues", d)).spacing(vec2(5., 5.)).show(ui, |ui| {
                for (pad, cue) in cues.into_iter().enumerate() {
                    let name = char::from(b'A' + pad as u8);
                    let label = cue.map_or_else(
                        || format!("{name}   +"),
                        |at| format!("{name}\n{}", time(at)),
                    );
                    let color = if cue.is_some() { BLUE } else { CTRL };
                    if ui
                        .add_sized([74., 45.], Button::new(label).fill(color))
                        .clicked()
                    {
                        app.hotcue(d, pad, ui.input(|i| i.modifiers.shift));
                    }
                    if pad % 4 == 3 {
                        ui.end_row();
                    }
                }
            });
            ui.small("Click to set or start here. Shift-click to clear.");
            ui.small("Recalling an exact cue releases Sync on this deck.");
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
            ui.horizontal(|ui| {
                let key = s.decks[d]
                    .track
                    .as_ref()
                    .and_then(|t| t.key.as_deref())
                    .unwrap_or("—");
                ui.label(format!("Source key  {key}"));
                if ui
                    .add_enabled(!s.decks[d].playing, Button::new("Unload"))
                    .clicked()
                {
                    app.unload(d);
                }
            });
        });
    if !open {
        app.pads = None;
    }
}
