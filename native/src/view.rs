mod artwork;
pub(crate) mod browser;
mod controls;
mod decks;
mod gain_gesture;
mod header;
mod lanes;
#[cfg(test)]
mod minimum;
mod mixer;
mod monitor;
mod performance;
mod phase;
mod pitch;
pub(crate) mod pitch_play;
mod quantize;
mod quit;
mod record;
pub(crate) mod roll;
pub(crate) mod scratch;
pub(crate) mod slip;
pub(crate) mod startup;
mod status;
pub(crate) mod tempo;
pub(crate) mod timing;
mod transport;

use crate::studio::Studio;
use controls::*;
use eframe::egui::*;
use std::{sync::Arc, time::Duration};

use crate::audio::display::{Channel, Snapshot};
pub use controls::style;

macro_rules! timed {
    ($bucket:ident, $draw:expr) => {{
        #[cfg(any(test, feature = "window-trace"))]
        {
            crate::checks::cost::measure(|c| &mut c.$bucket, || $draw)
        }
        #[cfg(not(any(test, feature = "window-trace")))]
        {
            $draw
        }
    }};
}

fn workspace(ui: &mut Ui, app: &mut Studio, rect: Rect, s: &Snapshot) {
    let (x, y, w, h) = (rect.left(), rect.top(), rect.width(), rect.height());
    let lanes_h = (h * 0.235).clamp(150., 300.);
    timed!(lanes, lanes::draw(ui, app, r(x, y, w, lanes_h), s));
    let deck_y = y + lanes_h + 3.;
    let board_h = (h * 0.44).clamp(if app.count == 4 { 282. } else { 246. }, 392.);
    let middle = if app.count == 4 { 224. } else { 134. };
    let side = (w - middle) / 2. - 4.;
    let row_h = board_h / (app.count / 2) as f32;
    let drop_pos = browser::drag::drop_position(ui);
    let mut drop_deck = None;
    timed!(
        decks,
        for d in 0..app.count {
            let area = r(
                if d % 2 == 0 { x } else { x + w - side },
                deck_y + (d / 2) as f32 * row_h,
                side,
                row_h - 3.,
            );
            if drop_pos.is_some_and(|p| area.contains(p)) {
                drop_deck = Some(d);
            }
            ui.push_id(("deck", d), |ui| {
                decks::panel(ui, app, d, s, area);
                browser::drag::deck(ui, app, d, area, &s.decks[d]);
            });
        }
    );
    timed!(
        mixer,
        mixer::mixer(
            ui,
            app,
            r(rect.center().x - middle / 2., deck_y, middle, board_h - 3.),
            s,
        )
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
    monitor::controls(ui, app, bar, s);
    let area = Rect::from_min_max(bar.left_bottom() + vec2(0., 3.), rect.right_bottom());
    timed!(library, browser::draw(ui, app, area, drop_deck, s.end_seen));
}

fn latch_requested(ctx: &Context) -> bool {
    let focused = ctx.memory(|m| m.focused());
    if focused.is_some_and(|id| TextEdit::load_state(ctx, id).is_some()) {
        return false;
    }
    ctx.input(|i| i.modifiers.is_none()
        && !i.events.iter().any(|e| matches!(e,Event::Ime(_)))
        && i.events.iter().any(|e|matches!(e,
            Event::Key {key:Key::Space,pressed:true,repeat:false,modifiers,..} if modifiers.is_none())))
}

impl Studio {
    #[cfg(test)]
    fn snapshot(&self) -> Snapshot {
        self.audio.edit(|e| self.read_snapshot(e))
    }

    fn read_snapshot(&self, e: &crate::engine::Engine) -> Snapshot {
        Snapshot {
            end_seen: e.decks.iter().any(|d| d.has_natural_end()),
            decks: std::array::from_fn(|i| {
                let d = &e.decks[i];
                Channel {
                    grid: d.grid.clone(),
                    synced: d.synced,
                    bar_compatible: d.bar_compatible(),
                    sync_loss: d.sync_loss,
                    loop_beats: d.active_beats().unwrap_or(f64::from(d.loop_beats)),
                    manual: d.manual_loop(),
                    reverse: d.reverse,
                    slip: d.slip,
                    slip_reverse: d.slip_reverse(),
                    slip_loop: d.slip_loop(),
                    censoring: d.censoring(),
                    rolling: d.rolling(),
                    repeat: d.repeat,
                    pitch_audition: d.pitch_audition(),
                    headphone: d.headphone,
                    key_lock: d.key_lock,
                    key_shift: d.key_shift,
                    key_sync: d.key_sync,
                    quantize: d.quantize,
                    loop_in: d.pending_loop_in(),
                    region: d.loop_range(),
                    leader: e.master_deck == Some(i),
                    track: d.track.clone(),
                    position: d.display_position(),
                    fraction: d.fraction(),
                    cue: d.cue_fraction(),
                    playing: d.playing,
                    can_drop: self.file_drop_available(i, d),
                    rate: d.rate,
                    bend: d.bend,
                    eq: d.eq,
                    filter: d.filter,
                    gain: d.gain,
                    muted: d.muted,
                    trim_db: d.trim_db,
                    route: d.route,
                    peak: e.peaks[i],
                }
            }),
            crossfade: e.crossfade,
            cue_mix: e.cue_mix,
            cue_level: e.cue_level,
            cue_master: e.cue_master,
            cue_split: e.cue_split,
            master: e.master,
            meter: self.audio.take_meter(e),
            mixer: e.mixer,
        }
    }
    pub fn draw(&mut self, ctx: &Context) {
        self.draw_at(ctx, std::time::Instant::now());
    }
    pub(crate) fn draw_at(&mut self, ctx: &Context, input_at: std::time::Instant) {
        if self.startup.is_some() {
            startup::show(ctx, self);
            return;
        }
        if self.quit == crate::studio::Quit::Ready {
            quit::handle(ctx, self);
            return;
        }
        // Let this frame's Stop claim the old deck before installing a ready load.
        self.check_midi(ctx);
        self.poll_midi();
        let pending = self.pending;
        let after_input = self.autoplay_waiting() || pending.iter().any(Option::is_some);
        if !after_input {
            timed!(load, self.tick());
        }
        scratch::release_stale(ctx, self);
        decks::cue::release_stale(ctx, self);
        transport::pointer_cue(ctx, self);
        let blocked = transport::blocked(ctx, self);
        roll::release_stale(ctx, self);
        slip::release_stale(ctx, self);
        pitch_play::release_stale(ctx, self);
        if self.restore_summary().is_none() {
            pitch::shortcuts(ctx, self);
        }
        let passive = !self.held.contains(&true)
            && !self.autoplay_due(false)
            && ctx.input(|i| {
                i.events
                    .iter()
                    .all(|e| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_)))
                    && !i.pointer.any_down()
                    && i.keys_down.is_empty()
                    && i.raw.dropped_files.is_empty()
                    && i.raw.hovered_files.is_empty()
            });
        let (s, deferred) = self.audio.display(passive, |e| self.read_snapshot(e));
        if deferred {
            ctx.request_repaint_after(Duration::from_millis(2));
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                header::header(ui, self, r(rect.left(), rect.top(), rect.width(), 44.), &s);
                let body = Rect::from_min_max(rect.min + vec2(0., 46.), rect.max);
                workspace(ui, self, body, &s);
            });
        timing::editor(ctx, self, &s, input_at);
        performance::panel(ctx, self, &s);
        slip::release_stale(ctx, self);
        pitch_play::release_stale(ctx, self);
        decks::cue::release_stale(ctx, self);
        tempo::finish_jog(ctx, self);
        header::zoom_keys(ctx, self, blocked);
        transport::keys(ctx, self, blocked);
        self.gain_pointer(ctx.input(|i| i.focused && i.pointer.primary_down()));
        // Release frame owners before a replacement can hand old PCM to the worker.
        let playing = s.decks.iter().any(|d| d.playing);
        drop(s);
        self.drain_retired();
        if after_input {
            timed!(load, self.tick());
            if pending != self.pending || (pending == [None; 4] && !self.autoplay_waiting()) {
                ctx.request_repaint();
            }
        }
        quit::handle(ctx, self);
        if playing {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.registering() {
            ctx.request_repaint();
        } else if self.busy() || self.saving() {
            ctx.request_repaint_after(Duration::from_millis(35));
        } else if self.loaded.iter().any(Option::is_some) {
            ctx.request_repaint_after(crate::studio::session::CHECKPOINT_INTERVAL);
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}
