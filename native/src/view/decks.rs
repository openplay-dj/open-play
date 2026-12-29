mod seek;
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
            zoom * (state.rate * (1. + state.bend)),
            !state.playing,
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
    let cue =
        button(ui, r(x, y - 17., cue_w, 34.), "cue", "CUE", GOLD, CTRL).on_hover_text(match d {
            0 => "Cue A (I) · hold to audition · W to keep playing",
            1 => "Cue B (K) · hold to audition · S to keep playing",
            _ => "Set while paused · hold to audition · press Space to latch",
        });
    if (cue.is_pointer_button_down_on() || cue.clicked_by(PointerButton::Primary))
        // A release over Cue and a fresh press elsewhere can share one frame.
        && ui.input(|i| i.focused && i.events.iter().any(|e| matches!(e,
            Event::PointerButton{pos,button:PointerButton::Primary,pressed:true,..}
                if cue.interact_rect.contains(*pos))))
        && ui.is_enabled()
        && !app.held[d]
    {
        app.act(d, Deck::cue_down);
        // A short tap can arrive entirely within one paint interval.
        if !ui.input(|i| i.pointer.primary_down()) {
            app.finish_pointer_cue(false);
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

pub fn panel(ui: &mut Ui, app: &mut Studio, d: usize, snapshot: &super::Snapshot, area: Rect) {
    let s = &snapshot.decks[d];
    let color = CHANNEL[d];
    ui.painter().rect_filled(area, 0., PANEL);
    ui.painter()
        .hline(area.x_range(), area.top() + 1., (2., color));
    if ui.is_enabled()
        && ui.input(|input| input.focused && input.pointer.primary_pressed())
        && ui.rect_contains_pointer(area)
    {
        app.active_deck = Some(d);
        ui.ctx().request_repaint();
    }
    if app.active_deck == Some(d) {
        ui.painter().hline(
            area.left() + 10. ..=area.left() + 56.,
            area.top() + 1.,
            (2., INK),
        );
    }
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
        empty::controls(ui, app, d, area);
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
        let row = &app.library.rows[i];
        for (slot, &seconds) in row.cues.iter().enumerate() {
            let Some(seconds) = seconds.filter(|&v| v < duration) else {
                continue;
            };
            let marker = row
                .pad_label(false, slot)
                .1
                .map_or(ON, |[r, g, b]| Color32::from_rgb(r, g, b));
            let at = x + w * (seconds / duration) as f32;
            ui.painter().vline(at, preview.y_range(), (1., marker));
            ui.painter()
                .circle_filled(pos2(at, preview.top() + 3.), 3., marker);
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
                "Scratch Banks, hot cues, beat jump, Reverse, Slip, Censor, Repeat, Key Lock, Key Sync, Previous and unload",
            )
            .clicked()
            {
                app.active_deck = Some(d);
                app.pads = Some(d);
            }

            super::timing::controls(ui, app, d, snapshot, body);
            if !pending {
                seek::preview(ui, app, d, preview, s.playing);
            }
            let stop = transport(ui, app, d, s, strip);
            super::tempo::controls(ui, app, d, s, strip);
            stop
        })
        .inner;
    let stop = button(ui, stop, "start", "Stop", INK, CTRL)
        .on_hover_text("Cancel pending load, stop and rewind");
    if primary_down(&stop) {
        // The shared decode can finish before release. Revoke only this deck's request.
        app.pending[d] = None;
        app.cancel_autoplay(d);
    }
    if stop.clicked() {
        app.act(d, Deck::stop);
    }
}

fn primary_down(response: &Response) -> bool {
    response.enabled()
        && response.is_pointer_button_down_on()
        && response.ctx.input(|i| i.pointer.primary_down())
}

mod empty;
