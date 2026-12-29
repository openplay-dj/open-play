use super::{Arc, PathBuf, pads, preview};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<crate::loudness::Level>,
    #[serde(
        default,
        skip_serializing_if = "crate::studio::gain::TrackGain::is_default"
    )]
    pub gain: crate::studio::gain::TrackGain,
    pub path: PathBuf,
    #[serde(default)]
    pub plays: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pcm_sha256: Option<[u8; 32]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate: Option<usize>,
    #[serde(with = "preview")]
    pub overview: Arc<[[f32; 3]]>,
    pub seconds: f64,
    #[serde(default)]
    pub bpm: Option<f64>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_window_seconds: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo_window_seconds: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_tempo_window_seconds: Option<u16>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual_key: bool,
    #[serde(default)]
    pub tags: crate::media::tags::Tags,
    #[serde(default)]
    pub cues: [Option<f64>; 8],
    #[serde(default)]
    pub loops: [Option<[f64; 2]>; 8],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) pad_labels: Option<Box<pads::Labels>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_timing: Option<crate::studio::timing::Timing>,
    #[serde(default)]
    pub grid_locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub batch_grid: bool,
    // Existing relative edits, locks and undo rely on the original analysis.
    #[serde(default)]
    pub phase: crate::grid::Phase,
    #[serde(default)]
    pub timing: crate::studio::timing::Timing,
}

impl Row {
    pub(super) fn new(path: std::path::PathBuf) -> Self {
        Self {
            added: Some(chrono::Local::now().date_naive().to_string()),
            level: None,
            gain: Default::default(),
            path,
            plays: 0,
            pcm_sha256: None,
            alternate: None,
            overview: std::sync::Arc::default(),
            seconds: 0.0,
            bpm: None,
            cues: [None; 8],
            loops: [None; 8],
            pad_labels: None,
            previous_timing: None,
            key: None,
            manual_key: false,
            tempo_window_seconds: None,
            previous_tempo_window_seconds: None,
            key_window_seconds: None,
            tags: Default::default(),
            grid_locked: false,
            batch_grid: false,
            phase: crate::grid::Phase::BassAttack,
            timing: Default::default(),
        }
    }

    pub fn base_bpm(&self) -> Option<f64> {
        self.timing.base_bpm(self.bpm)
    }

    pub(super) fn marks_fit(&self, duration: f64) -> bool {
        self.cues.iter().flatten().all(|t| *t <= duration + 1e-6)
            && self.loops.iter().flatten().all(|r| r[1] <= duration + 1e-6)
    }

    pub(super) fn valid(&self) -> bool {
        let partial = |s: u16| {
            crate::studio::analysis::WINDOW_SECONDS.contains(&s)
                && f64::from(s) < self.seconds
                && self.pcm_sha256.is_some()
        };
        self.path.is_absolute()
            && self
                .key_window_seconds
                .is_none_or(|s| partial(s) && !self.manual_key && self.key.is_some())
            && self
                .tempo_window_seconds
                .is_none_or(|s| partial(s) && self.timing.fixed.is_some())
            && self.previous_tempo_window_seconds.is_none_or(|s| {
                partial(s)
                    && self
                        .previous_timing
                        .as_ref()
                        .is_some_and(|t| t.fixed.is_some())
            })
            && self.added.as_deref().is_none_or(super::smart::valid_date)
            && self.gain.valid()
            && self
                .level
                .is_none_or(|l| l.valid() && self.pcm_sha256.is_some())
            && self.tags.valid_edits()
            && self.valid_pad_labels()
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
            && std::iter::once(&self.timing)
                .chain(&self.previous_timing)
                .all(|t| {
                    t.valid()
                        && (t.detected_scale.is_none()
                            || t.base_bpm(self.bpm)
                                .is_some_and(|bpm| (30.0..=300.).contains(&bpm)))
                })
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
