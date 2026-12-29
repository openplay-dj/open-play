use eframe::egui::*;
pub const NAMES: [&str; 4] = ["A", "B", "C", "D"];
pub const CHANNEL: [Color32; 4] = [
    Color32::from_rgb(255, 164, 70),
    Color32::from_rgb(72, 192, 255),
    Color32::from_rgb(192, 139, 255),
    Color32::from_rgb(76, 216, 191),
];
pub const INK: Color32 = Color32::from_gray(233);
pub const SUB: Color32 = Color32::from_gray(167);
pub const PANEL: Color32 = Color32::from_gray(17);
pub const CTRL: Color32 = Color32::from_gray(36);
pub const HOVER: Color32 = Color32::from_gray(58);
pub const DARK: Color32 = Color32::from_gray(7);
pub const BLUE: Color32 = Color32::from_rgb(47, 119, 237);
pub const GOLD: Color32 = Color32::from_rgb(255, 210, 103);
pub const ON: Color32 = Color32::from_rgb(145, 198, 255);
pub fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn text(ui: &Ui, pos: Pos2, anchor: Align2, s: impl ToString, size: f32, c: Color32) {
    ui.painter()
        .text(pos, anchor, s, FontId::proportional(size), c);
}
pub fn label(ui: &Ui, rect: Rect, s: &str, size: f32, c: Color32) {
    let p = ui.painter().with_clip_rect(rect);
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        s.to_string(),
        FontId::proportional(size),
        c,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(rect.left_center() - vec2(0., g.size().y / 2.), g, c);
}
pub fn time(sec: f64) -> String {
    let n = (sec * 10.) as usize;
    format!("{:02}:{:02}.{}", n / 600, n / 10 % 60, n % 10)
}
pub fn button(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash,
    s: &str,
    fg: Color32,
    bg: Color32,
) -> Response {
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s));
    ui.painter().rect_filled(
        rect,
        3.,
        if resp.is_pointer_button_down_on() {
            BLUE
        } else if resp.hovered() || resp.has_focus() {
            HOVER
        } else {
            bg
        },
    );
    text(ui, rect.center(), Align2::CENTER_CENTER, s, 13., fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn fader(ui: &mut Ui, rect: Rect, name: &str, v: &mut f32, reset: f32, color: Color32) -> bool {
    stepped_fader(ui, rect, name, v, reset, color, 0.01)
}
pub fn stepped_fader(
    ui: &mut Ui,
    rect: Rect,
    name: &str,
    v: &mut f32,
    reset: f32,
    color: Color32,
    step_size: f32,
) -> bool {
    let vertical = rect.height() > rect.width();
    let resp = ui.interact(rect, ui.id().with(name), Sense::click_and_drag());
    let c = rect.center();
    let (a, b) = if vertical {
        (
            rect.center_bottom() - vec2(0., 5.),
            rect.center_top() + vec2(0., 5.),
        )
    } else {
        (
            rect.left_center() + vec2(5., 0.),
            rect.right_center() - vec2(5., 0.),
        )
    };
    let old = *v;
    let focused = resp.has_focus();
    let pointer = resp.interact_pointer_pos();
    let reset_requested = ui.input(|i| {
        (i.modifiers.command || i.modifiers.ctrl)
            && (pointer.is_some() || (focused && i.key_pressed(Key::Home)))
    });
    if resp.double_clicked() || reset_requested {
        *v = reset;
    } else if let Some(p) = pointer {
        *v = ((p - a).dot(b - a) / (b - a).length_sq()).clamp(0., 1.);
    }
    if focused {
        let step = ui.input(|i| {
            (i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp)) as i8
                - (i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown)) as i8
        });
        if step != 0 && !reset_requested {
            *v = (*v + step as f32 * step_size).clamp(0., 1.);
        }
    }
    let h = a + (b - a) * *v;
    let p = ui.painter();
    p.line_segment([a, b], Stroke::new(3., HOVER));
    p.line_segment(
        [if reset == 0.5 { c } else { a }, h],
        Stroke::new(2., color),
    );
    let sz = if vertical {
        vec2(23., 9.)
    } else {
        vec2(10., 19.)
    };
    p.rect_filled(
        Rect::from_center_size(h, sz),
        2.,
        if resp.hovered() || resp.has_focus() {
            color
        } else {
            INK
        },
    );
    resp.widget_info(|| WidgetInfo::slider(true, (*v).into(), name));
    resp.on_hover_text(format!("{name} · double-click to reset"));
    old != *v
}
pub enum Dial<'a> {
    Eq(&'a str, &'a str, f32),
    Filter(&'a str),
}

pub fn dial(ui: &mut Ui, rect: Rect, kind: Dial<'_>, v: &mut f32, color: Color32) -> bool {
    let (name, min, max, drag, step_size) = match kind {
        Dial::Eq(_, band, boost) => (band, -24.0, boost, 0.3, 1.),
        Dial::Filter(_) => ("FILTER", -1., 1., 0.01, 0.01),
    };
    let resp = ui.interact(rect, ui.id().with(name), Sense::click_and_drag());
    let old = *v;
    if resp.is_pointer_button_down_on() {
        resp.request_focus();
    }
    if resp.dragged() {
        // Keep the same drag distance on both boost ranges, even across zero.
        let scale = if matches!(kind, Dial::Eq(..)) {
            max / 12.
        } else {
            1.
        };
        let start = if *v > 0. { *v / scale } else { *v };
        let next = start - resp.drag_delta().y * drag;
        *v = (if next > 0. { next * scale } else { next }).clamp(min, max);
    }
    if resp.double_clicked() {
        *v = 0.;
    }
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        ui.input(|i| {
            if i.modifiers.is_none() {
                let step = i.key_pressed(Key::ArrowUp) as i8 - i.key_pressed(Key::ArrowDown) as i8;
                *v = if i.key_pressed(Key::Home) {
                    0.
                } else {
                    (*v + step as f32 * step_size).clamp(min, max)
                };
            }
        });
    }
    if v.abs() < 0.00001 {
        *v = 0.;
    }
    let center = rect.center() - vec2(0., 7.);
    let radius = ((rect.height() - 20.) / 2.).clamp(9., 16.);
    let radial = |t: f32| vec2(t.sin(), -t.cos()) * radius;
    let angle = 2.42 * *v / if *v > 0. { max } else { -min };
    for i in -20..20 {
        let t = i as f32 * 0.121;
        let col = if t >= angle.min(0.) && t < angle.max(0.) {
            color
        } else {
            HOVER
        };
        ui.painter().line_segment(
            [center + radial(t), center + radial(t + 0.121)],
            Stroke::new(3., col),
        );
    }
    ui.painter().line_segment(
        [center + radial(angle) * 0.27, center + radial(angle)],
        Stroke::new(
            2.,
            if resp.has_focus() || resp.hovered() {
                color
            } else {
                INK
            },
        ),
    );
    let s = match kind {
        Dial::Filter(_) if *v != 0. => format!(
            "{} {:.0}",
            if *v < 0. { "LP" } else { "HP" },
            v.abs() * 100.
        ),
        Dial::Eq(..) if resp.hovered() || resp.dragged() || *v != 0. => format!("{:+.1}", *v),
        _ => name.into(),
    };
    text(
        ui,
        rect.center_bottom() - vec2(0., 2.),
        Align2::CENTER_BOTTOM,
        s,
        11.,
        SUB,
    );
    let desc = match kind {
        Dial::Eq(deck, _, _) => format!("Deck {deck} {name} {:+.1} dB · max +{max} dB", *v),
        Dial::Filter(deck) => format!("Deck {deck} filter · down for low-pass, up for high-pass"),
    };
    resp.widget_info(|| WidgetInfo::slider(true, (*v).into(), &desc));
    resp.on_hover_text(format!(
        "{desc} · drag vertically or use ↑/↓ · double-click or Home to reset"
    ));
    old != *v
}

pub fn style(ctx: &Context) {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::BLACK;
    v.extreme_bg_color = CTRL;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = BLUE;
    ctx.set_visuals(v);
}
