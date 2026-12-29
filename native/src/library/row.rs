use super::Row;

impl Row {
    pub(super) fn new(path: std::path::PathBuf) -> Self {
        Self {
            added: Some(chrono::Local::now().date_naive().to_string()),
            level: None,
            gain: Default::default(),
            path,
            plays: 0,
            pcm_sha256: None,
            overview: std::sync::Arc::default(),
            seconds: 0.0,
            bpm: None,
            cues: [None; 8],
            loops: [None; 8],
            previous_timing: None,
            key: None,
            manual_key: false,
            tags: Default::default(),
            grid_locked: false,
            batch_grid: false,
            phase: crate::grid::Phase::BassAttack,
            timing: Default::default(),
        }
    }

    pub(super) fn marks_fit(&self, duration: f64) -> bool {
        self.cues.iter().flatten().all(|t| *t <= duration + 1e-6)
            && self.loops.iter().flatten().all(|r| r[1] <= duration + 1e-6)
    }

    pub(super) fn valid(&self) -> bool {
        self.path.is_absolute()
            && self.added.as_deref().is_none_or(super::smart::valid_date)
            && self.gain.valid()
            && self
                .level
                .is_none_or(|l| l.valid() && self.pcm_sha256.is_some())
            && self.tags.valid_edits()
            && (!self.manual_key
                || self
                    .key
                    .as_deref()
                    .and_then(crate::key::Key::parse)
                    .is_some())
            && (!self.batch_grid
                || (self.timing.fixed.is_some()
                    && self.timing.shift == 0.
                    && self.previous_timing.is_some()))
            && self.seconds.is_finite()
            && self.seconds >= 0.
            && self.timing.valid()
            && self.previous_timing.iter().all(|t| t.valid())
            && self
                .cues
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.)
            && self
                .loops
                .iter()
                .flatten()
                .all(|[a, b]| a.is_finite() && b.is_finite() && *a >= 0. && b - a >= 0.001 - 1e-10)
            && self.bpm.is_none_or(|v| (1.0..=999.).contains(&v))
    }
}
