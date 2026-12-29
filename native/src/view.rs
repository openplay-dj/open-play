mod browser;
mod controls;
mod decks;
mod header;
mod mixer;
mod performance;
mod status;
mod tempo;
mod timing;

use crate::{media::Track, studio::Studio};
use controls::*;
use eframe::egui::*;
use std::{sync::Arc, time::Duration};

struct Snapshot {
    decks: [Channel; 4],
    crossfade: f32,
    master: f32,
    equal_power: bool,
}

struct Channel {
    grid: Option<Arc<crate::grid::Grid>>,
    synced: bool,
    loop_beats: u8,
    region: Option<(f64, f64)>,
    leader: bool,
    track: Option<Arc<Track>>,
    position: f64,
    fraction: f64,
    cue: f64,
    playing: bool,
    rate: f64,
    bend: f64,
    eq: [f32; 3],
    gain: f32,
    peak: f32,
    muted: bool,
    trim_db: f32,
    route: crate::engine::Route,
}

pub fn style(ctx: &Context) {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::BLACK;
    v.extreme_bg_color = CTRL;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = BLUE;
    ctx.set_visuals(v);
}

fn workspace(ui: &mut Ui, app: &mut Studio, rect: Rect, s: &Snapshot) {
    let (x, y, w, h) = (rect.left(), rect.top(), rect.width(), rect.height());
    let lanes_h = (h * 0.235).clamp(150., 300.);
    let lane_h = lanes_h / app.count as f32;
    let mut draw_lanes = || {
        for d in 0..app.count {
            decks::lane(
                ui,
                r(x, y + d as f32 * lane_h, w, lane_h - 1.),
                d,
                &s.decks[d],
                app.zoom,
                &mut app.lanes[d],
            );
        }
    };
    #[cfg(test)]
    crate::checks::cost::measure(|c| &mut c.lanes, &mut draw_lanes);
    #[cfg(not(test))]
    draw_lanes();
    let deck_y = y + lanes_h + 3.;
    let board_h = (h * 0.44).clamp(if app.count == 4 { 282. } else { 246. }, 392.);
    let middle = if app.count == 4 { 224. } else { 134. };
    let side = (w - middle) / 2. - 4.;
    let row_h = board_h / (app.count / 2) as f32;
    for d in 0..app.count {
        let area = r(
            if d % 2 == 0 { x } else { x + w - side },
            deck_y + (d / 2) as f32 * row_h,
            side,
            row_h - 3.,
        );
        ui.push_id(("deck", d), |ui| {
            decks::panel(ui, app, d, &s.decks[d], area)
        });
    }
    mixer::mixer(
        ui,
        app,
        r(rect.center().x - middle / 2., deck_y, middle, board_h - 3.),
        s,
    );
    let bar = r(x, deck_y + board_h, w, 36.);
    ui.painter().rect_filled(bar, 0., PANEL);
    let c = bar.center();
    let mut f = (s.crossfade + 1.) / 2.;
    if fader(
        ui,
        r(c.x - 120., c.y - 14., 240., 28.),
        "Crossfader",
        &mut f,
        0.5,
        ON,
    ) {
        app.audio.edit(|e| e.crossfade = 2. * f - 1.);
    }
    text(
        ui,
        c - vec2(134., 0.),
        Align2::RIGHT_CENTER,
        mixer::side_label(s, app.count, true),
        13.,
        INK,
    );
    text(
        ui,
        c + vec2(134., 0.),
        Align2::LEFT_CENTER,
        mixer::side_label(s, app.count, false),
        13.,
        INK,
    );
    status::bar_status(ui, app, bar, s);
    browser::browser(
        ui,
        app,
        Rect::from_min_max(bar.left_bottom() + vec2(0., 3.), rect.right_bottom()),
    );
}

impl Studio {
    fn snapshot(&self) -> Snapshot {
        self.audio.edit(|e| Snapshot {
            decks: std::array::from_fn(|i| {
                let d = &e.decks[i];
                Channel {
                    grid: d.grid.clone(),
                    synced: d.synced,
                    loop_beats: d.loop_beats,
                    region: d.loop_range(),
                    leader: e.master_deck == Some(i),
                    track: d.track.clone(),
                    position: d.position,
                    fraction: d.fraction(),
                    cue: d.cue_fraction(),
                    playing: d.playing,
                    rate: d.rate,
                    bend: d.bend,
                    eq: d.eq,
                    gain: d.gain,
                    muted: d.muted,
                    trim_db: d.trim_db,
                    route: d.route,
                    peak: e.peaks[i],
                }
            }),
            crossfade: e.crossfade,
            master: e.master,
            equal_power: e.equal_power,
        })
    }
    pub fn draw(&mut self, ctx: &Context) {
        #[cfg(test)]
        crate::checks::cost::measure(|c| &mut c.load, || self.tick());
        #[cfg(not(test))]
        self.tick();
        let drops = browser::dropped(ctx);
        if !drops.is_empty() {
            self.import(drops, false);
        }
        if ctx.input(|i| !i.focused || !i.pointer.primary_down()) {
            self.release_cues();
        }
        if ctx.input(|i| {
            i.focused
                && i.modifiers.is_none()
                && i.events.iter().any(|event| {
                    matches!(
                        event,
                        Event::Key {
                            key: Key::Space,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
        }) {
            for d in 0..self.count {
                if self.held[d] {
                    self.act(d, crate::engine::Deck::toggle);
                }
            }
        }
        let s = self.snapshot();
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                header::header(ui, self, r(rect.left(), rect.top(), rect.width(), 44.), &s);
                workspace(
                    ui,
                    self,
                    Rect::from_min_max(rect.min + vec2(0., 46.), rect.max),
                    &s,
                );
            });
        timing::editor(ctx, self, &s);
        performance::panel(ctx, self, &s);
        if s.decks.iter().any(|d| d.playing) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.busy() || self.saving() {
            ctx.request_repaint_after(Duration::from_millis(35));
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}
