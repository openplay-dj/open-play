use super::*;
use crate::grid::{Grid, drift};
use crate::studio::timing::Marker;
use std::sync::{Arc, Weak, mpsc};

type Outcome = (drift::Review, Vec<(f64, f64)>);

#[derive(Default)]
pub(crate) struct DriftCheck {
    owner: Option<(usize, u64, Weak<Grid>)>,
    pending: Option<mpsc::Receiver<Outcome>>,
    result: Option<Outcome>,
    staged: bool,
    failed: bool,
}

impl DriftCheck {
    pub(super) fn clear(&mut self) {
        // Keep the receiver until the worker exits. Reopening the window
        // can't start a second scan or reuse the discarded result.
        self.owner = None;
        self.result = None;
        self.staged = false;
        self.failed = false;
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => self.failed = self.owner.is_some(),
            Ok(report) if self.owner.is_some() => self.result = Some(report),
            Ok(_) => {}
        }
        self.pending = None;
    }

    fn start(&mut self, ctx: &Context, track: Arc<Track>, grid: Arc<Grid>) {
        let (tx, rx) = mpsc::sync_channel(1);
        let wake = ctx.clone();
        let task = std::thread::Builder::new()
            .name("open-play-drift".into())
            .spawn(move || {
                let report = drift::check(&track.samples, &grid);
                drop(track);
                let _ = tx.send(report);
                wake.request_repaint();
            });
        self.failed = task.is_err();
        self.pending = task.ok().map(|_| rx);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        d: usize,
        epoch: u64,
        track: &Arc<Track>,
        grid: &Arc<Grid>,
    ) -> Option<Timing> {
        if self.owner.as_ref().is_some_and(|(deck, generation, g)| {
            *deck != d || *generation != epoch || !g.ptr_eq(&Arc::downgrade(grid))
        }) {
            self.clear();
        }
        self.poll();
        if self.pending.is_some() {
            ui.label("Checking the whole track…");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return None;
        }
        let Some((report, sections)) = &self.result else {
            if ui
                .button("Check drift")
                .on_hover_text(
                    "Compare the grid with attacks across this track. No changes are saved.",
                )
                .clicked()
            {
                self.owner = Some((d, epoch, Arc::downgrade(grid)));
                self.start(ui.ctx(), track.clone(), grid.clone());
                ui.ctx().request_repaint();
            }
            if self.failed {
                ui.label("Check interrupted. Try again.");
            }
            return None;
        };
        let coverage = format!("{}/{} sections", report.windows, report.total);
        if !report.reliable {
            ui.label(format!("Limited evidence · {coverage}"));
            ui.small("Too few consistent attacks to assess drift.");
            return None;
        }
        let status = match report.drift_ms {
            Some(ms) => format!("Estimated drift up to {ms:.1} ms"),
            None => "No sustained drift over 10 ms".into(),
        };
        ui.label(format!("{status} · {coverage}"));
        ui.small(format!(
            "Early attack offset {:+.1} ms · {} matches",
            report.offset_ms, report.events
        ))
            .on_hover_text("Positive means attacks fall after the grid. Only supported sections count. This does not identify downbeats.");
        if !report.improved {
            if report.drift_ms.is_some() {
                ui.small("No reliable correction found. Review the grid manually.");
            }
            return None;
        }
        ui.label(format!(
            "95th percentile error  {:.1} → {:.1} ms",
            report.before_p95, report.proposed_p95
        ));
        if !self.staged {
            if ui.button("Stage correction").clicked() {
                self.staged = true;
            }
            return None;
        }
        ui.label(format!(
            "Draft · {:.3} BPM · {} {}",
            sections[0].1,
            sections.len() - 1,
            if sections.len() == 2 {
                "marker"
            } else {
                "markers"
            }
        ));
        ui.small("Saving replaces tempo, offset and markers on all copies.");
        ScrollArea::vertical()
            .id_salt("proposed markers")
            .max_height(68.)
            .show(ui, |ui| {
                for &(seconds, tempo) in sections {
                    ui.label(format!("{seconds:.3} s   ·   {tempo:.3} BPM"));
                }
            });
        ui.horizontal(|ui| {
            let save = ui.button("Save grid").clicked();
            if ui.button("Discard").clicked() {
                self.staged = false;
            }
            save
        })
        .inner
        .then(|| Timing {
            fixed: Some(sections[0].1),
            anchor: sections[0].0,
            shift: 0.,
            markers: sections
                .iter()
                .skip(1)
                .map(|&(seconds, bpm)| Marker { seconds, bpm })
                .collect(),
        })
    }
}
