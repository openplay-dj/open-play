use super::{Channel, controls::*};
use crate::studio::Studio;
use eframe::egui::*;

pub fn controls(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel, strip: Rect) {
    let color = CHANNEL[d];
    let center = strip.center().y;
    let right = strip.right();
    let mut tempo = (0.5 - (s.rate - 1.) / 0.32) as f32;
    if fader(
        ui,
        r(right - 28., strip.top(), 28., strip.height()),
        "Tempo",
        &mut tempo,
        0.5,
        color,
    ) {
        app.audio
            .edit(|e| e.set_rate(d, 1. + (0.5 - tempo as f64) * 0.32));
    }
    let radius = ((strip.height() - 6.) / 2.)
        .min((strip.width() - 300.) / 2.)
        .clamp(20., 44.);
    let dial = pos2(right - radius - 36., center);
    ui.painter().circle_filled(dial, radius, DARK);
    ui.painter()
        .circle_stroke(dial, radius, (2., if s.playing { color } else { HOVER }));
    let pct = (s.rate - 1.) * 100.;
    let percent = if pct.abs() < 0.005 {
        "0.0%".into()
    } else {
        format!("{pct:+.1}%")
    };
    text(
        ui,
        dial - vec2(0., if radius > 30. { 6. } else { 0. }),
        Align2::CENTER_CENTER,
        percent,
        if radius > 30. { 16. } else { 11. },
        INK,
    );
    if radius > 30. {
        text(
            ui,
            dial + vec2(0., 12.),
            Align2::CENTER_CENTER,
            "TEMPO",
            10.,
            SUB,
        );
    }
    let x = dial.x - radius - 80.;
    let lx = strip.left() + if strip.width() < 410. { 128. } else { 176. };
    let width = (x - lx - 4.).min(66.);
    let mut command = None;
    let label = if s.manual {
        "Exit".into()
    } else {
        format!("Loop {}", s.loop_beats)
    };
    if button(
        ui,
        r(lx, center - 27., width, 25.),
        "loop",
        &label,
        INK,
        if s.region.is_some() { BLUE } else { CTRL },
    )
    .on_hover_text("Toggle beat loop · exit in place")
    .clicked()
    {
        command = Some(None);
    }
    let half = (width - 2.) * 0.5;
    for (i, (title, n)) in [("½", s.loop_beats / 2), ("×2", s.loop_beats * 2)]
        .into_iter()
        .enumerate()
    {
        let enabled = !s.manual && (1..=32).contains(&n);
        if button(
            ui,
            r(lx + i as f32 * (half + 2.), center + 2., half, 25.),
            ("loop size", i),
            title,
            if enabled { INK } else { SUB },
            CTRL,
        )
        .clicked()
            && enabled
        {
            command = Some(Some(n));
        }
    }
    if let Some(length) = command {
        let result = app.audio.edit(|e| {
            let deck = &mut e.decks[d];
            if let Some(n) = length {
                deck.set_loop_beats(n)?;
            } else {
                deck.toggle_loop()?;
            }
            e.transport_changed();
            Ok::<(), String>(())
        });
        app.message = result.err().unwrap_or_default();
    }
    if x - strip.left() > 315. {
        text(
            ui,
            pos2(strip.left() + 255., center - 10.),
            Align2::LEFT_CENTER,
            "REMAIN",
            10.,
            SUB,
        );
        if let Some(t) = &s.track {
            text(
                ui,
                pos2(strip.left() + 255., center + 8.),
                Align2::LEFT_CENTER,
                time((t.samples.len() as f64 - s.position) / t.rate as f64),
                13.,
                INK,
            );
        }
    }
    let mut bend = 0.;
    for (i, (name, fine, sign)) in [("‹", "−", -1.), ("›", "+", 1.)].into_iter().enumerate() {
        let x = x + i as f32 * 35.;
        if button(
            ui,
            r(x, center - 27., 32., 25.),
            ("step", i),
            fine,
            INK,
            CTRL,
        )
        .on_hover_text("Adjust tempo by 0.1%")
        .clicked()
        {
            app.audio.edit(|e| {
                e.set_rate(d, e.decks[d].rate + sign * 0.001);
            });
        }
        if button(
            ui,
            r(x, center + 2., 32., 25.),
            ("bend", i),
            name,
            color,
            CTRL,
        )
        .on_hover_text("Hold to nudge, release to return")
        .is_pointer_button_down_on()
        {
            bend = sign * 0.04;
        }
    }
    if !ui.input(|i| i.focused) || !s.playing {
        bend = 0.;
    }
    if s.bend != bend {
        app.audio.edit(|e| e.decks[d].bend = bend);
    }
}
