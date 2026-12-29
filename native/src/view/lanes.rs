use super::*;
use crate::wave::Lane;

pub(super) fn draw(ui: &mut Ui, app: &mut Studio, strip: Rect, s: &Snapshot) {
    let vertical = app.library.vertical_waves;
    let phase = app.phase && s.decks.iter().any(|ch| ch.track.is_some());
    let count = app.count as f32;
    for hidden in &mut app.lanes[app.count..] {
        hidden.clear();
    }
    for d in 0..app.count {
        let mut area = if vertical {
            let w = strip.width() / count;
            r(
                strip.left() + d as f32 * w,
                strip.top(),
                w - 1.,
                strip.height(),
            )
        } else {
            let h = strip.height() / count;
            r(
                strip.left(),
                strip.top() + d as f32 * h,
                strip.width(),
                h - 1.,
            )
        };
        if phase {
            let readout = if vertical {
                let footer = area.with_min_y(area.bottom() - 34.);
                area.max.y = footer.top();
                footer
            } else {
                let side = area.with_min_x(area.right() - 180.);
                area.max.x = side.left();
                side
            };
            phase::draw(ui, s, d, readout);
        }
        let state = &s.decks[d];
        let lane = Lane {
            rect: area.shrink2(vec2(42., 1.)),
            vertical,
        };
        let p = ui.painter();
        p.rect_filled(area, 0., Color32::BLACK);
        if let Some(track) = &state.track {
            let seconds = app.zoom * (state.rate * (1. + state.bend));
            app.lanes[d].draw(p, lane, track, state.position, seconds, !state.playing);
            timing::ticks(p, lane, state, track, seconds);
        } else {
            app.lanes[d].clear();
            let rect = lane.rect;
            p.hline(
                rect.x_range(),
                rect.center().y,
                (1., if vertical { HOVER } else { CTRL }),
            );
            p.vline(
                rect.center().x,
                rect.y_range(),
                (1., if vertical { CTRL } else { HOVER }),
            );
        }
        badges(ui, area, d, state);
        scratch::lane(ui, app, lane, d, state);
    }
}

fn badges(ui: &Ui, area: Rect, d: usize, state: &Channel) {
    let p = ui.painter();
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
