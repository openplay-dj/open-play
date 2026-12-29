use super::*;

pub(super) fn lane_label(ui: &Ui, area: Rect, d: usize, s: &Channel) {
    let active = s.key_lock || s.key_shift != 0;
    let at = area.left_center() + vec2(20., 0.);
    text(
        ui,
        at - vec2(0., if active { 7. } else { 0. }),
        Align2::CENTER_CENTER,
        NAMES[d],
        17.,
        CHANNEL[d],
    );
    if !active {
        return;
    }
    let badge = match (s.key_lock, s.key_shift) {
        (true, 0) => "LOCK".to_owned(),
        (true, v) => format!("K{v:+}"),
        (_, v) => format!("{v:+}"),
    };
    text(ui, at + vec2(0., 9.), Align2::CENTER_CENTER, badge, 11., ON);
    let tip = format!(
        "Deck {} · Key Lock {} · {:+} semitones",
        NAMES[d],
        if s.key_lock { "on" } else { "off" },
        s.key_shift
    );
    let response = ui.interact(
        area.with_max_x(area.left() + 40.),
        ui.id().with(("lane_pitch", d)),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &tip));
    response.on_hover_text(tip);
}

fn ready(app: &Studio, d: usize, s: &Channel) -> bool {
    s.track.is_some() && app.pending[d].is_none() && !app.held[d]
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let enabled = ready(app, d, s);
    let shift = s.key_shift;
    let mut lock = s.key_lock;
    ui.push_id(("pitch", d, app.deck_epoch[d], enabled), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if ui
                .add_enabled(enabled, Checkbox::new(&mut lock, "Key Lock"))
                .on_hover_text("Keep pitch steady when tempo changes. Keeps any manual key shift.")
                .on_disabled_hover_text("Finish loading and release Cue first.")
                .changed()
            {
                app.set_pitch(d, lock, shift);
            }
            if ui
                .add_enabled(
                    enabled && shift > -24,
                    Button::new("Key −").min_size(vec2(48., 26.)),
                )
                .on_hover_text("Lower by one semitone and enable Key Lock")
                .clicked()
            {
                app.set_pitch(d, true, shift - 1);
            }
            ui.add_sized(
                [44., 26.],
                Label::new(RichText::new(format!("{shift:+} st")).color(ON)),
            )
            .on_hover_text("Semitones relative to the original key");
            if ui
                .add_enabled(
                    enabled && shift < 24,
                    Button::new("Key +").min_size(vec2(48., 26.)),
                )
                .on_hover_text("Raise by one semitone and enable Key Lock")
                .clicked()
            {
                app.set_pitch(d, true, shift + 1);
            }
            if ui
                .add_enabled(enabled, Button::new("Reset key").min_size(vec2(74., 26.)))
                .on_hover_text("Return to the source key and enable Key Lock")
                .clicked()
            {
                app.set_pitch(d, true, 0);
            }
        });
    });
}

pub(super) fn key_sync(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel) {
    let source = s.track.as_ref().and_then(|t| t.key.as_deref());
    let shifted = source.and_then(|key| crate::key::shifted(key, s.key_shift));
    let source = source.unwrap_or("—");
    let label = match shifted.as_deref() {
        Some(key) if s.key_lock && key != source => format!("Key {source} → {key}"),
        _ => format!("Source key  {source}"),
    };
    ui.add_sized([94., 26.], Label::new(label).truncate())
        .on_hover_text(format!("Estimated source key · {source}"));
    let enabled = ready(app, d, s) && (shifted.is_some() || s.key_sync);
    ui.push_id(("key_sync", d, app.deck_epoch[d], enabled), |ui| {
        let button = Button::new("Key Sync")
            .selected(s.key_sync)
            .min_size(vec2(68., 26.));
        if ui
            .add_enabled(enabled, button)
            .on_hover_text(if s.key_sync {
                "Release Key Sync and retain this pitch"
            } else {
                "Find a compatible key with the other playing decks"
            })
            .on_disabled_hover_text("Load a track with a detected key and release Cue first.")
            .clicked()
        {
            app.sync_key(d);
        }
    });
}

pub(super) fn shortcuts(ctx: &Context, app: &mut Studio) {
    if super::transport::blocked(ctx, app) || ctx.memory(|m| m.focused().is_some()) {
        return;
    }
    let mut toggle = [false; 2];
    let allowed = |mods| super::transport::playback_modifiers(mods, app.library.playback_shift);
    ctx.input_mut(|input| {
        if !input.focused
            || !allowed(input.modifiers)
            || input
                .events
                .iter()
                .any(|e| matches!(e, Event::Ime(_) | Event::WindowFocused(false)))
        {
            return;
        }
        input.events.retain(|event| {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
                && allowed(*modifiers)
                && let Some(d) = [Key::F5, Key::F10].iter().position(|k| k == key)
            {
                toggle[d] = true;
                return false;
            }
            true
        });
    });
    for (d, pressed) in toggle.into_iter().enumerate() {
        if pressed {
            let (lock, shift) = app
                .audio
                .edit(|e| (e.decks[d].key_lock, e.decks[d].key_shift));
            app.set_pitch(d, !lock, shift);
        }
    }
}
