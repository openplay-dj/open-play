// Opt-in native timing probe. Never open an audio output, write a library,
// synthesize input or put track names into the trace.
use crate::{checks::cost, studio::Studio, view};
use eframe::egui;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub fn run() -> eframe::Result {
    let mut files: Vec<_> = std::env::args_os().skip(2).map(PathBuf::from).collect();
    let unique: std::collections::HashSet<_> =
        files.iter().filter_map(|p| p.canonicalize().ok()).collect();
    assert!(
        files.len() == 5 && unique.len() == 5 && files.iter().all(|f| f.is_file()),
        "Supply five distinct local tracks."
    );
    let incoming = files.pop().unwrap();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360., 900.])
            .with_min_inner_size([970., 700.])
            .with_active(false),
        ..Default::default()
    };
    eframe::run_native(
        "Open Play · muted replacement trace",
        options,
        Box::new(move |cc| {
            view::style(&cc.egui_ctx);
            let mut app = Studio::with_cue(4, None, false, false)?;
            app.zoom = 16.;
            app.import(files, true);
            Ok(Box::new(Trace {
                app,
                incoming,
                phase: Phase::Loading,
                started: Instant::now(),
                last: None,
                samples: Vec::with_capacity(1500),
                previous: [0.; 3],
                first: [0.; 3],
                max_error: 0.,
            }))
        }),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Loading,
    Playing,
    Replacing,
    Settling,
    Finished,
}

struct Sample {
    phase: Phase,
    ui: Duration,
    stages: cost::Cost,
    gap: Duration,
    frame_work: Option<Duration>,
}

struct Trace {
    app: Studio,
    incoming: PathBuf,
    phase: Phase,
    started: Instant,
    last: Option<Instant>,
    samples: Vec<Sample>,
    previous: [f64; 3],
    first: [f64; 3],
    max_error: f64,
}

impl Trace {
    fn start(&mut self) {
        assert!(self.app.loaded.iter().all(Option::is_some));
        self.app.audio.edit(|e| {
            for (i, d) in e.decks.iter_mut().enumerate() {
                d.seek(0.28 + i as f64 * 0.08);
                d.toggle();
            }
            for d in 1..4 {
                e.sync(d).expect("Use tracks with compatible beat grids");
            }
            self.first = std::array::from_fn(|i| e.decks[i].position);
        });
        self.previous = self.first;
        self.phase = Phase::Playing;
    }

    fn observe(&mut self) {
        self.app.audio.edit(|e| {
            assert_eq!(e.master_deck, Some(0));
            let beat = |i: usize| {
                let d = &e.decks[i];
                assert!(d.playing && (i == 0 || d.synced));
                d.grid.as_ref().unwrap().beat_at(d.position)
            };
            for i in 0..3 {
                let p = e.decks[i].position;
                assert!(p >= self.previous[i], "Deck moved backwards");
                self.previous[i] = p;
                let delta = beat(i) - beat(0);
                assert!(delta.is_finite());
                self.max_error = self.max_error.max((delta - delta.round()).abs());
            }
            assert_eq!(e.decks[3].playing, self.phase == Phase::Playing);
        });
    }

    fn report(&self) {
        assert!(
            self.previous
                .iter()
                .zip(self.first)
                .all(|(&p, start)| p > start)
        );
        assert_eq!(self.app.loaded[3].as_ref(), Some(&self.incoming));
        assert_eq!(self.app.library.rows.len(), 5);
        assert!(self.app.library.rows.iter().all(|r| !r.overview.is_empty()));
        for phase in [Phase::Playing, Phase::Replacing, Phase::Settling] {
            let mut rows: Vec<_> = self.samples.iter().filter(|s| s.phase == phase).collect();
            let n = rows.len();
            assert!(n > 0);
            rows.sort_by_key(|s| s.gap);
            let worst = rows[n - 1];
            let long = rows
                .iter()
                .filter(|s| s.gap > Duration::from_millis(33))
                .count();
            println!(
                "{phase:?} n={n} entry-gap median={:?} p95={:?} max={:?} over33ms={long} preceding_ui={:?} stages={:?}",
                rows[n / 2].gap,
                rows[(n - 1) * 95 / 100].gap,
                worst.gap,
                worst.ui,
                worst.stages
            );
            let threshold = Duration::from_millis(33);
            for s in rows.iter().rev().take(5).take_while(|s| s.gap > threshold) {
                println!(
                    "long gap={:?} ui={:?} eframe_excluding_swap={:?}",
                    s.gap, s.ui, s.frame_work
                );
            }
            println!(
                "peak eframe work excluding swap {:?}",
                rows.iter().filter_map(|s| s.frame_work).max()
            );
            let heavy = rows.iter().max_by_key(|s| s.ui).unwrap();
            println!(
                "max_ui={:?} stages={:?} following_gap={:?}",
                heavy.ui, heavy.stages, heavy.gap
            );
        }
        println!(
            "A-C advanced, D replaced paused, five previews, max grid residual {:.8} beats",
            self.max_error
        );
        assert!(self.max_error < 0.0001);
    }
}

impl eframe::App for Trace {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        input.events.clear();
        input.dropped_files.clear();
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let now = Instant::now();
        if self.phase == Phase::Finished {
            return;
        }
        // A second egui layout pass in the same frame has no new swap.
        if ctx.current_pass_index() > 0 {
            self.app.draw(ctx);
            return;
        }
        assert!(
            now.duration_since(self.started) < Duration::from_secs(120),
            "Trace timed out"
        );
        assert!(!self.app.audible && !self.app.audio.failed());
        if let Some(last) = self.last.replace(now)
            && let Some(s) = self.samples.last_mut()
        {
            s.gap = now - last;
            // Last eframe Glow timer includes tessellation and paint but excludes
            // buffer swap. Its boundaries differ from update-to-update intervals.
            s.frame_work = frame.info().cpu_usage.map(Duration::from_secs_f32);
        }
        let _ = cost::take();
        let mut phase = self.phase;
        self.app.draw(ctx);
        let ui = now.elapsed();
        let stages = cost::take();
        if phase == Phase::Loading {
            if !self.app.busy() {
                self.start();
                self.started = now;
                println!(
                    "Muted native viewport {:?} scale {}",
                    ctx.screen_rect().size(),
                    ctx.pixels_per_point()
                );
                ctx.request_repaint();
            }
            return;
        }
        self.observe();
        match phase {
            Phase::Playing if now.duration_since(self.started) >= Duration::from_secs(1) => {
                self.app.audio.edit(|e| e.decks[3].pause());
                self.app.import(vec![self.incoming.clone()], false);
                self.app.request(4, 3);
                assert_eq!(self.app.pending[3], Some(4));
                self.phase = Phase::Replacing;
                phase = Phase::Replacing;
            }
            Phase::Replacing if !self.app.busy() => {
                println!("D handoff ui={ui:?} stages={stages:?}");
                self.phase = Phase::Settling;
                self.started = now;
            }
            Phase::Settling if now.duration_since(self.started) >= Duration::from_secs(1) => {
                self.app.stop_all();
                self.report();
                self.phase = Phase::Finished;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            _ => {}
        }
        self.samples.push(Sample {
            phase,
            ui,
            stages,
            gap: Duration::ZERO,
            frame_work: None,
        });
    }
}
