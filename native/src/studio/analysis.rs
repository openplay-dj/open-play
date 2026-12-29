use super::{Arc, Decoded, Studio, timing::Timing};
use crate::{grid::BpmRange, library::Row};
use std::sync::Weak;

pub const WINDOW_SECONDS: std::ops::RangeInclusive<u16> = 6..=1800;

#[derive(Clone, Copy)]
pub struct Options {
    pub level: bool,
    pub tempo: bool,
    pub key: bool,
    pub replace_tempo: bool,
    pub replace_key: bool,
    pub range: BpmRange,
    pub window_seconds: Option<u16>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            tempo: true,
            level: false,
            key: true,
            replace_tempo: false,
            replace_key: false,
            range: BpmRange::default(),
            window_seconds: None,
        }
    }
}

pub(super) struct Request {
    pub window_seconds: Option<u16>,
    pub level: bool,
    pub original: Option<Weak<Row>>,
    pub tempo: Option<BpmRange>,
    pub key: bool,
}

#[derive(Default)]
pub(super) struct Progress {
    remaining: usize,
    updated: usize,
    partial: usize,
    skipped: usize,
    failed: usize,
    last_error: Option<String>,
    unknown: usize,
    last_issue: Option<crate::key::Rejection>,
}

impl Studio {
    pub fn analyzing(&self) -> bool {
        self.analysis.remaining > 0
    }

    fn eligible(&self, index: usize, row: &Row) -> bool {
        !row.grid_locked
            && !self.loaded.iter().flatten().any(|p| p == &row.path)
            && !self.deck_requested(index)
    }

    pub fn can_edit_key(&self, index: usize) -> bool {
        self.library
            .rows
            .get(index)
            .is_some_and(|row| self.eligible(index, row))
    }

    pub fn analyze_rows(&mut self, rows: impl IntoIterator<Item = usize>, options: Options) {
        if self.analyzing() {
            self.message = "Finish or cancel the current analysis first.".into();
            return;
        }
        if !(options.key || options.tempo || options.level)
            || (options.tempo && !options.range.valid())
        {
            self.message = "Choose a field and check the BPM range.".into();
            return;
        }
        if options
            .window_seconds
            .is_some_and(|s| !WINDOW_SECONDS.contains(&s))
        {
            self.message = "Set the analysis window to 6–1800 seconds.".into();
            return;
        }
        let mut batch = Progress::default();
        for index in rows {
            let Some(row) = self.library.rows.get(index) else {
                continue;
            };
            if matches!(self.queue.get(&index), Some(Some(_))) {
                continue;
            }
            let editable = row.timing == Timing::default() && row.previous_timing.is_none();
            let tempo = options.tempo
                && ((editable && (row.bpm.is_none() || options.replace_tempo))
                    || (row.batch_grid && options.replace_tempo));
            let key = options.key && !row.manual_key && (row.key.is_none() || options.replace_key);
            if !(tempo || key || options.level)
                || !self.eligible(index, row)
                || self
                    .job
                    .as_ref()
                    .is_some_and(|j| j.index == index && !self.cancelled(j))
            {
                batch.skipped += 1;
                continue;
            }
            self.queue.insert(
                index,
                Some(Request {
                    level: options.level,
                    window_seconds: options.window_seconds,
                    original: Some(Arc::downgrade(row)),
                    tempo: tempo.then_some(options.range),
                    key,
                }),
            );
            batch.remaining += 1;
        }
        self.message = if batch.remaining == 0 {
            "No eligible tracks. Check saved values, locks and loaded decks.".into()
        } else {
            format!(
                "Analysis · {} queued · {} skipped",
                batch.remaining, batch.skipped
            )
        };
        self.analysis = batch;
    }

    // One writer can change the row while a file is queued or decoding.
    // Library::edit_row uses Arc::make_mut, invalidating the old weak handle.
    pub(super) fn current_analysis(&self, index: usize, request: &Request) -> bool {
        self.library.rows.get(index).is_some_and(|row| {
            request.original.as_ref().is_none_or(|original| {
                Weak::ptr_eq(original, &Arc::downgrade(row)) && self.eligible(index, row)
            })
        })
    }

    pub(super) fn remove_queued(&mut self, index: usize) {
        self.preview_priority.remove(&index);
        if let Some(Some(_)) = self.queue.remove(&index) {
            self.analysis_result(Ok(false));
        }
    }

    pub(super) fn analysis_result(&mut self, result: Result<bool, String>) {
        let batch = &mut self.analysis;
        match result {
            Ok(true) => batch.updated += 1,
            Ok(false) => batch.skipped += 1,
            Err(error) => {
                batch.failed += 1;
                batch.last_error = Some(error);
            }
        }
        batch.remaining -= 1;
        if batch.remaining == 0 {
            self.message = format!(
                "Analysis · {} measured · {} unchanged · {} failed",
                batch.updated, batch.skipped, batch.failed
            );
            if batch.partial > 0 {
                self.message
                    .push_str(&format!(" · {} with partial estimates", batch.partial));
            }
            if let Some(issue) = batch.last_issue {
                let noun = if batch.unknown == 1 { "key" } else { "keys" };
                self.message
                    .push_str(&format!(" · {} unknown {noun} · {issue}", batch.unknown));
            }
            if let Some(error) = &batch.last_error {
                self.message.push_str(&format!(" · {error}"));
            }
        }
    }

    pub(super) fn finish_analysis(
        &mut self,
        index: usize,
        request: Request,
        result: Result<Decoded, String>,
    ) {
        let manual = request.original.is_some();
        let valid = self.current_analysis(index, &request) && !self.deck_requested(index);
        let outcome = match result {
            Ok(decoded) => {
                let applied = if valid {
                    self.apply_analysis(index, request, &decoded)
                } else {
                    Ok(false)
                };
                self.retire(Arc::new(decoded.track));
                applied
            }
            Err(error) if valid => Err(format!(
                "{} · {error}",
                super::title(&self.library.rows[index].path)
            )),
            Err(_) => Ok(false),
        };
        if manual {
            self.analysis_result(outcome);
        } else if let Err(error) = outcome {
            self.source_status(index, true);
            self.message = error;
        }
    }

    fn apply_analysis(
        &mut self,
        index: usize,
        request: Request,
        decoded: &Decoded,
    ) -> Result<bool, String> {
        let track = &decoded.track;
        let seconds = track.samples.len() as f64 / track.rate as f64;
        self.library
            .check_source(index, decoded.digest, &track.overview, seconds)?;
        if request.original.is_some()
            && let Some(issue) = decoded.key_issue
        {
            self.analysis.unknown += 1;
            self.analysis.last_issue = Some(issue);
            #[cfg(test)]
            println!("Row {index} · key skipped · {issue}");
        }
        let saved = &self.library.rows[index];
        let automatic = request.original.is_none();
        let protect_grid = automatic
            && (saved.grid_locked
                || saved.bpm.is_some()
                || saved.timing != Timing::default()
                || saved.previous_timing.is_some());
        let protect_key =
            saved.manual_key || (automatic && (saved.grid_locked || saved.key.is_some()));
        let new_grid = track
            .grid
            .as_ref()
            .filter(|_| request.tempo.is_some() && !protect_grid)
            .map(|g| Timing::from_sections(&g.draft_sections()))
            .filter(|t| {
                t.valid()
                    && t.anchor < seconds
                    && t.markers.last().is_none_or(|m| m.seconds < seconds)
            });
        let key = track.key.as_ref().filter(|_| request.key && !protect_key);
        let tags = track.tags.with_edits_from(&self.library.rows[index].tags);
        self.library.set_preview(index, &track.overview, seconds);
        let settings = self.library.auto_gain;
        let row = self.library.edit_row(index);
        if let Some(level) = decoded.level {
            row.record_level(level, settings);
        }
        row.pcm_sha256 = Some(decoded.digest);
        row.tags = tags;
        let measured = decoded.level.is_some() || new_grid.is_some() || key.is_some();
        let partial = request.window_seconds.filter(|&s| f64::from(s) < seconds);
        if !automatic && partial.is_some() && (new_grid.is_some() || key.is_some()) {
            self.analysis.partial += 1;
        }
        if let Some(grid) = new_grid {
            row.previous_tempo_window_seconds =
                std::mem::replace(&mut row.tempo_window_seconds, partial);
            row.previous_timing = Some(std::mem::replace(&mut row.timing, grid));
            row.batch_grid = true;
        }
        if let Some(key) = key {
            row.key = Some(key.clone());
            row.key_window_seconds = partial;
        }
        self.source_status(index, false);
        self.mark_row(index, true);
        Ok(measured)
    }
}
