use super::*;
use crate::grid::{BpmRange, Grid, drift};
use crate::studio::timing::Marker;
use std::sync::{Arc, Weak, mpsc};

enum Outcome {
    Drift(drift::Review, Vec<(f64, f64)>),
    Fresh(Option<Analysis>),
}

struct Analysis {
    grid: Grid,
    sections: Vec<(f64, f64)>,
}

#[derive(Default)]
pub(crate) struct DriftCheck {
    owner: Option<(usize, u64, Weak<Grid>)>,
    pending: Option<mpsc::Receiver<Outcome>>,
    result: Option<Outcome>,
    staged: bool,
    failed: bool,
    range: BpmRange,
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

    fn start(&mut self, ctx: &Context, track: Arc<Track>, reference: Option<Arc<Grid>>) {
        let (tx, rx) = mpsc::sync_channel(1);
        let wake = ctx.clone();
        let range = self.range;
        let task = std::thread::Builder::new()
            .name("open-play-grid-review".into())
            .spawn(move || {
                let report = match reference {
                    Some(grid) => {
                        let (report, sections) = drift::check(&track.samples, &grid);
                        Outcome::Drift(report, sections)
                    }
                    None => Outcome::Fresh(range.analyze(&track.samples, track.rate).map(|grid| {
                        Analysis {
                            sections: grid.draft_sections(),
                            grid,
                        }
                    })),
                };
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
        grid: Option<&Arc<Grid>>,
        position: f64,
    ) -> Option<Timing> {
        let current = grid.map(Arc::downgrade).unwrap_or_default();
        if self.owner.as_ref().is_some_and(|(deck, generation, g)| {
            *deck != d || *generation != epoch || !g.ptr_eq(&current)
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
        let Some(result) = &self.result else {
            ui.horizontal(|ui| {
                ui.label("BPM range");
                let min = ui.label("Min");
                ui.add(DragValue::new(&mut self.range.min).range(30..=299))
                    .labelled_by(min.id);
                let max = ui.label("Max");
                ui.add(DragValue::new(&mut self.range.max).range(31..=300))
                    .labelled_by(max.id);
                if ui
                    .small_button("Reset range")
                    .on_hover_text("Use the import range of 70–190 BPM")
                    .clicked()
                {
                    self.range = BpmRange::default();
                }
            });
            if !self.range.valid() {
                ui.small("Minimum BPM must be below maximum BPM.");
            }
            ui.horizontal(|ui| {
                let drift = ui
                    .add_enabled(grid.is_some(), Button::new("Check drift"))
                    .on_hover_text("Compare the grid with attacks across this track.")
                    .clicked();
                let fresh = ui
                    .add_enabled(self.range.valid(), Button::new("Reanalyze beats"))
                    .on_hover_text(
                        "Search this BPM range for a new grid. Imports keep their default range.",
                    )
                    .clicked();
                if drift || fresh {
                    self.owner = Some((d, epoch, current));
                    self.start(
                        ui.ctx(),
                        track.clone(),
                        if drift { grid.cloned() } else { None },
                    );
                    ui.ctx().request_repaint();
                }
            });
            if self.failed {
                ui.label("Check interrupted. Try again.");
            }
            return None;
        };
        let (report, sections) = match result {
            Outcome::Drift(report, sections) => (report, sections),
            Outcome::Fresh(Some(candidate)) => {
                let Analysis {
                    grid: candidate,
                    sections,
                } = candidate;
                if let Some(old) = grid {
                    let before = old.frame_at(old.beat_at(position).round());
                    let after = candidate.frame_at(candidate.beat_at(before).round());
                    let delta = 1000. * (after - before) / track.rate as f64;
                    ui.label(format!("Nearest beat shift here  {delta:+.1} ms"));
                }
                let (save, discard) = draft(ui, sections);
                if discard {
                    self.clear();
                }
                return save;
            }
            Outcome::Fresh(None) => {
                ui.label("No reliable pulse found. Grid unchanged.");
                if ui.button("Back").clicked() {
                    self.clear();
                }
                return None;
            }
        };
        if !self.staged && ui.small_button("Back").clicked() {
            self.clear();
            return None;
        }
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
        let (save, discard) = draft(ui, sections);
        if discard {
            self.staged = false;
        }
        save
    }
}

fn draft(ui: &mut Ui, sections: &[(f64, f64)]) -> (Option<Timing>, bool) {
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
        .show_rows(
            ui,
            ui.text_style_height(&TextStyle::Body),
            sections.len(),
            |ui, range| {
                for &(seconds, tempo) in &sections[range] {
                    ui.label(format!("{seconds:.3} s   ·   {tempo:.3} BPM"));
                }
            },
        );
    let (save, discard) = ui
        .horizontal(|ui| {
            (
                ui.button("Save grid").clicked(),
                ui.button("Discard").clicked(),
            )
        })
        .inner;
    (
        save.then(|| Timing {
            fixed: Some(sections[0].1),
            anchor: sections[0].0,
            shift: 0.,
            markers: sections
                .iter()
                .skip(1)
                .map(|&(seconds, bpm)| Marker { seconds, bpm })
                .collect(),
        }),
        discard,
    )
}

#[cfg(test)]
mod tests;
