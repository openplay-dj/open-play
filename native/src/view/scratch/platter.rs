use super::*;
use crate::studio::PlatterSpeed;

pub(super) struct Spin {
    center: Pos2,
    dead: f32,
    last: Option<f64>,
    rpm: f64,
}

impl Spin {
    fn angle(&self, p: Pos2) -> Option<f64> {
        let delta = p - self.center;
        (delta.is_finite() && delta.length() >= self.dead)
            .then(|| f64::from(delta.y).atan2(f64::from(delta.x)))
    }

    pub(super) fn turn(&mut self, p: Pos2) -> f64 {
        let now = self.angle(p);
        let last = std::mem::replace(&mut self.last, now);
        let (Some(a), Some(b)) = (last, now) else {
            return 0.;
        };
        // Screen Y increases downward. Unwrap the shortest clockwise arc.
        use std::f64::consts::{PI, TAU};
        let angle = (b - a + PI).rem_euclid(TAU) - PI;
        angle / TAU * 60. / self.rpm
    }
}

pub(in crate::view) fn dial(resp: &Response, app: &mut Studio, d: usize, state: &Channel) {
    let ctx = &resp.ctx;
    let speed = app.library.platter_speed;
    resp.context_menu(|ui| {
        ui.label("Virtual deck speed");
        for choice in [PlatterSpeed::Rpm33, PlatterSpeed::Rpm45] {
            if ui
                .selectable_label(speed == choice, format!("{} RPM", choice as u8))
                .clicked()
            {
                if choice != speed {
                    app.library.platter_speed = choice;
                    app.mark_settings_dirty();
                }
                ui.close();
            }
        }
    });
    if app.scratch.0.is_some()
        || !resp.drag_started_by(PointerButton::Primary)
        || !ctx.input(|i| i.focused && i.modifiers.is_none() && !i.key_down(Key::Escape))
    {
        return;
    }
    let Some(origin) = ctx.input(|i| i.pointer.press_origin()) else {
        return;
    };
    let radius = resp.rect.width() * 0.5;
    let mut spin = Spin {
        center: resp.rect.center(),
        dead: radius * 0.15,
        last: None,
        rpm: f64::from(speed as u8),
    };
    spin.last = spin.angle(origin);
    if spin.last.is_none() || origin.distance(spin.center) > radius {
        return;
    }
    let Some(t) = &state.track else {
        return;
    };
    let duration = t.samples.len() as f64 / f64::from(t.rate);
    let Some(position) = app.begin_scratch(d) else {
        return;
    };
    let (time, dt) = ctx.input(|i| (i.time, i.stable_dt));
    app.scratch.0 = Some(Hold {
        deck: d,
        epoch: app.deck_epoch[d],
        source: Source::Rotary(spin),
        position,
        duration,
        time: time - f64::from(dt),
    });
    // The threshold-crossing event already moved away from the press point.
    release_stale(ctx, app);
}

#[cfg(test)]
#[test]
fn scratch_turn_crosses_seam_and_reanchors_after_center() {
    let mut spin = Spin {
        center: Pos2::ZERO,
        dead: 3.,
        last: None,
        rpm: 33.,
    };
    let step = 60. / 33. / 4.;
    assert_eq!(spin.turn(pos2(-12., 12.)), 0.);
    assert!((spin.turn(pos2(-12., -12.)) - step).abs() < 1e-8);
    assert!((spin.turn(pos2(-12., 12.)) + step).abs() < 1e-8);
    assert_eq!(spin.turn(pos2(0., 2.)), 0.);
    assert_eq!(spin.turn(pos2(12., 0.)), 0.);
}
