use super::{Channel, controls::*};
use crate::{engine::Deck, studio::Studio, wave};
use eframe::egui::*;

pub fn lane(ui: &Ui, area: Rect, d: usize, state: &Channel, zoom: f64, scroll: &mut wave::Scroll) {
    let p = ui.painter();
    let draw = area.shrink2(vec2(42., 1.));
    p.rect_filled(area, 0., Color32::BLACK);
    if let Some(track) = &state.track {
        scroll.draw(
            p,
            draw,
            track,
            state.position,
            state.rate * (1. + state.bend),
            zoom,
        );
        super::timing::ticks(p, draw, state, track, zoom);
    } else {
        p.hline(draw.x_range(), draw.center().y, (1., CTRL));
        p.vline(draw.center().x, draw.y_range(), (1., HOVER));
    }
    let color = CHANNEL[d];
    super::pitch::lane_label(ui, area, d, state);
    let badge = if state.censoring {
        "CNS"
    } else if state.slip_reverse || state.slip_loop {
        "SLIP"
    } else if state.reverse {
        "REV"
    } else {
        ""
    };
    if !badge.is_empty() {
        text(
            ui,
            area.right_center() + vec2(-19., 6.),
            Align2::CENTER_CENTER,
            badge,
            12.,
            GOLD,
        );
    }
    p.circle_filled(
        area.right_center() - vec2(19., if badge.is_empty() { 0. } else { 7. }),
        3.,
        if state.playing { color } else { CTRL },
    );
}

fn transport(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel, strip: Rect) -> Rect {
    let x = strip.left();
    let y = strip.center().y;
    let (cue_w, play_w, gap) = if strip.width() < 410. {
        (38., 42., 3.)
    } else {
        (54., 63., 6.)
    };
    let play_x = x + cue_w + gap;
    let stop_x = play_x + play_w + gap;
    let cue = button(ui, r(x, y - 17., cue_w, 34.), "cue", "CUE", GOLD, CTRL)
        .on_hover_text("Set while paused · hold to audition · press Space to latch");
    if (cue.is_pointer_button_down_on() || cue.clicked_by(PointerButton::Primary))
        && ui.input(|i| i.focused && i.pointer.primary_pressed())
        && ui.is_enabled()
        && !app.held[d]
    {
        app.act(d, Deck::cue_down);
        // A short tap can arrive entirely within one paint interval.
        if !ui.input(|i| i.pointer.primary_down()) {
            app.finish_cues(false);
        }
    }
    let play = button(
        ui,
        r(play_x, y - 17., play_w, 34.),
        "play",
        if s.pitch_audition {
            "Latch"
        } else if s.playing {
            "Pause"
        } else {
            "Play"
        },
        INK,
        if s.playing { BLUE } else { CTRL },
    );
    if play.is_pointer_button_down_on() {
        app.cancel_autoplay(d);
    }
    if ui.is_enabled() && play.clicked() {
        app.act(d, Deck::toggle);
    }
    r(stop_x, y - 17., 38., 34.)
}

pub fn panel(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel, area: Rect) {
    let color = CHANNEL[d];
    ui.painter().rect_filled(area, 0., PANEL);
    ui.painter()
        .hline(area.x_range(), area.top() + 1., (2., color));
    let body = area.shrink2(vec2(10., 5.));
    let (x, y, w) = (body.left(), body.top(), body.width());
    if s.track.is_none() {
        text(
            ui,
            pos2(x + 7., y + 15.),
            Align2::CENTER_CENTER,
            NAMES[d],
            17.,
            color,
        );
    }
    let tags = app.timing_row(d).map(|i| &app.library.rows[i].tags);
    let mut inset = 0.;
    let name = if let Some(i) = app.pending[d] {
        format!(
            "Loading  {}",
            crate::studio::title(&app.library.rows[i].path)
        )
    } else if let Some(next) = app.autoplay_pending(d) {
        format!(
            "Next · {}",
            crate::studio::title(&app.library.rows[next].path)
        )
    } else if let Some(row) = app.missing_assignment(d) {
        crate::studio::title(&app.library.rows[row].path)
    } else {
        if let Some(cover) = tags.and_then(|t| t.cover.as_ref())
            && w >= 420.
        {
            super::artwork::paint(ui, cover, r(x + 52., y + 2., 26., 26.));
            inset = 32.;
        }
        tags.map(|t| t.title())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| app.loaded[d].as_deref().map(crate::studio::title))
            .unwrap_or_else(|| "Empty deck".into())
    };
    let name = if s.repeat {
        format!("↻  {name}")
    } else {
        name
    };
    label(
        ui,
        r(
            x + inset + if s.track.is_some() { 52. } else { 25. },
            y,
            w - inset - if s.track.is_some() { 301. } else { 30. },
            30.,
        ),
        &name,
        15.,
        INK,
    );
    let Some(t) = &s.track else {
        if let Some(row) = app.missing_assignment(d) {
            let rect = Rect::from_center_size(area.center(), vec2(112., 32.));
            if button(
                ui,
                rect,
                ("retry", d, row),
                &format!("Retry {}", NAMES[d]),
                GOLD,
                CTRL,
            )
            .on_hover_text(
                "Reconnect the drive or Relink in the library, then restore this deck paused.",
            )
            .clicked()
            {
                app.retry_restore(d);
            }
            return;
        }
        if app.pending[d].is_none() && app.double_source(d).is_some() {
            let rect = Rect::from_center_size(area.center() + vec2(0., 23.), vec2(92., 28.));
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                super::performance::double_button(ui, app, d);
            });
        }
        text(
            ui,
            area.center() - vec2(0., 10.),
            Align2::CENTER_CENTER,
            format!("Load {} from the library", NAMES[d]),
            14.,
            SUB,
        );
        return;
    };
    text(
        ui,
        pos2(body.right() - 183., y + 15.),
        Align2::RIGHT_CENTER,
        time(s.position / t.rate as f64),
        13.,
        INK,
    );
    let preview = r(x, y + 32., w, (body.height() * 0.31).clamp(34., 68.));
    wave::overview(ui.painter(), preview, t, s.fraction, s.cue);
    if let Some((a, b)) = s.region {
        let at = |n: f64| x + w * (n / t.samples.len() as f64) as f32;
        let span = r(
            at(a),
            preview.top(),
            (at(b) - at(a)).max(2.),
            preview.height(),
        );
        ui.painter()
            .rect_filled(span, 0., BLUE.gamma_multiply(0.38));
        for edge in [span.left(), span.right()] {
            ui.painter().vline(edge, span.y_range(), (1., ON));
        }
    }
    if let Some(i) = app.timing_row(d) {
        let duration = t.samples.len() as f64 / t.rate as f64;
        for seconds in app.library.rows[i]
            .cues
            .iter()
            .flatten()
            .filter(|&&v| v < duration)
        {
            let at = x + w * (*seconds / duration) as f32;
            ui.painter().vline(at, preview.y_range(), (1., ON));
            ui.painter()
                .circle_filled(pos2(at, preview.top() + 3.), 3., ON);
        }
    }
    let strip = Rect::from_min_max(preview.left_bottom() + vec2(0., 3.), body.right_bottom());
    // A press belongs to one loaded track. Even reloading the same row must
    // invalidate an unfinished gesture, without changing sibling deck IDs.
    let pending = app.pending[d].is_some();
    let stop = ui
        .push_id((app.deck_epoch[d], pending), |ui| {
            if pending {
                ui.disable();
            }
            let backward = s.reverse || s.slip_reverse || s.censoring;
            if button(
                ui,
                r(x, y + 2., 46., 26.),
                "pads",
                &format!("{} {}▾", NAMES[d], if backward { "◀ " } else { " " }),
                if backward { GOLD } else { color },
                CTRL,
            )
            .on_hover_text(
                "Hot cues, beat jump, Reverse, Slip, Censor, Repeat, Key Lock, Key Sync and unload",
            )
            .clicked()
            {
                app.pads = Some(d);
            }

            super::timing::controls(ui, app, d, s, body);
            let seek = ui
                .interact(preview, ui.id().with("seek"), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            if !pending
                && !app.held[d]
                && let Some(p) = seek.interact_pointer_pos()
            {
                app.cancel_autoplay(d);
                let fraction = ((p.x - preview.left()) / w) as f64;
                app.audio.edit(|e| {
                    e.decks[d].seek(fraction);
                    if e.decks[d].playing {
                        e.grid_changed(d);
                    } else {
                        e.transport_changed();
                    }
                });
            }
            let stop = transport(ui, app, d, s, strip);
            super::tempo::controls(ui, app, d, s, strip);
            stop
        })
        .inner;
    let stop = button(ui, stop, "start", "Stop", INK, CTRL)
        .on_hover_text("Cancel pending load, stop and rewind");
    if stop.is_pointer_button_down_on() {
        app.cancel_autoplay(d);
    }
    if stop.clicked() {
        app.act(d, Deck::stop);
    }
}
