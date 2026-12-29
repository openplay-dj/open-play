mod jog;
use super::{Channel, controls::*};
use crate::studio::Studio;
use eframe::egui::*;
pub(super) use jog::finish_jog;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct PitchRange {
    selected: u16,
    displayed: u16,
}

impl Default for PitchRange {
    fn default() -> Self {
        Self {
            selected: 8,
            displayed: 8,
        }
    }
}

impl PitchRange {
    pub(crate) fn hardware_span(&self) -> f64 {
        f64::from(self.selected) / 100.
    }

    pub(crate) fn reset_display(&mut self) {
        self.displayed = self.selected;
    }

    fn follow(&mut self, rate: f64) -> f64 {
        let needed = (rate - 1.).abs() * 100.;
        if needed > self.displayed as f64 + 1e-8 {
            self.displayed = [16, 50]
                .into_iter()
                .find(|n| needed <= *n as f64 + 1e-8)
                .unwrap_or(300);
        }
        self.displayed as f64 / 50.
    }

    pub(crate) fn cycle(&mut self) {
        self.selected = match self.selected {
            8 => 16,
            16 => 50,
            _ => 8,
        };
        self.reset_display();
    }
}

fn adjust(app: &mut Studio, d: usize, change: impl FnOnce(f64) -> f64) {
    let result = app.audio.edit(|e| e.set_rate(d, change(e.decks[d].rate)));
    app.message = result.err().unwrap_or_default().into();
}

pub(super) fn controls(ui: &mut Ui, app: &mut Studio, d: usize, s: &Channel, strip: Rect) {
    let color = CHANNEL[d];
    let center = strip.center().y;
    let right = strip.right();
    let span = app.pitch[d].follow(s.rate);
    let mut tempo = (0.5 - (s.rate - 1.) / span) as f32;
    if stepped_fader(
        ui,
        r(right - 28., strip.top(), 28., strip.height()),
        "Tempo",
        &mut tempo,
        0.5,
        color,
        (0.001 / span) as f32,
    ) {
        adjust(app, d, |_| 1. + (0.5 - tempo as f64) * span);
    }
    let radius = ((strip.height() - 6.) / 2.)
        .min((strip.width() - 300.) / 2.)
        .clamp(20., 44.);
    let dial = pos2(right - radius - 36., center);
    ui.painter().circle_filled(dial, radius, DARK);
    ui.painter()
        .circle_stroke(dial, radius, (2., if s.playing { color } else { HOVER }));
    let pitch = app.pitch[d];
    let auto = pitch.displayed > pitch.selected;
    let range = format!("±{}%", pitch.displayed);
    let resp = ui.interact(
        Rect::from_center_size(dial, Vec2::splat(radius * 2.)),
        ui.id().with("range"),
        Sense::click_and_drag(),
    );
    super::scratch::dial(&resp, app, d, s);
    let rpm = app.library.platter_speed as u8;
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            ui.is_enabled(),
            format!(
                "Deck {} tempo range {range}, selected ±{}%. Drag to scratch at {rpm} RPM.",
                NAMES[d], pitch.selected
            ),
        )
    });
    if resp.hovered() || resp.has_focus() {
        ui.painter().circle_stroke(dial, radius, (2., INK));
    }
    if resp
        .on_hover_text(format!(
            "Drag to scratch · Right-click to change {rpm} RPM · Click to change range · selected ±{}% · {}",
            pitch.selected,
            if auto {
                "auto-expanded to show actual pitch"
            } else {
                "8, 16 or 50%"
            }
        ))
        .clicked()
    {
        app.pitch[d].cycle();
    }
    let pct = (s.rate - 1.) * 100.;
    let percent = if pct.abs() < 0.005 {
        "0.0%".into()
    } else {
        format!("{pct:+.1}%")
    };
    text(
        ui,
        dial - vec2(0., if radius > 30. { 7. } else { 6. }),
        Align2::CENTER_CENTER,
        percent,
        if radius > 30. { 16. } else { 11. },
        INK,
    );
    let caption = if auto && radius >= 32. {
        format!("{range} AUTO")
    } else {
        range
    };
    text(
        ui,
        dial + vec2(0., if radius > 30. { 11. } else { 6. }),
        Align2::CENTER_CENTER,
        caption,
        if radius > 30. { 10. } else { 9. },
        if auto { GOLD } else { SUB },
    );
    let x = dial.x - radius - 80.;
    let lx = strip.left() + if strip.width() < 410. { 128. } else { 176. };
    let width = (x - lx - 4.).min(66.);
    let mut command = None;
    let label = if s.manual {
        "Exit".into()
    } else if s.loop_beats < 1. {
        format!("Loop 1/{}", s.loop_beats.recip())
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
    for (i, (title, n)) in [("½", s.loop_beats / 2.), ("×2", s.loop_beats * 2.)]
        .into_iter()
        .enumerate()
    {
        let enabled = !s.manual
            && if s.region.is_some() {
                (0.03125..=128.).contains(&n)
            } else {
                (1.0..=32.).contains(&n)
            };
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
            command = Some(Some(i == 1));
        }
    }
    if let Some(length) = command {
        app.edit_loop(d, |deck| match length {
            Some(double) => deck.resize_loop(double),
            None => deck.toggle_loop(),
        });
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
            adjust(app, d, |rate| {
                (rate + sign * 0.001).clamp(1. - span * 0.5, 1. + span * 0.5)
            });
        }
        let nudge = button(
            ui,
            r(x, center + 2., 32., 25.),
            ("bend", i),
            name,
            if s.bend * sign > 0. { DARK } else { color },
            if s.bend * sign > 0. { color } else { CTRL },
        );
        jog::pointer(nudge, app, d, i, sign);
    }
}
