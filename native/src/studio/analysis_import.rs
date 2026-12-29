use super::analysis::{Options, Request};
use crate::{grid::BpmRange, library::Row};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportAnalysis {
    pub enabled: bool,
    #[serde(default)]
    pub level: bool,
    pub tempo: bool,
    pub key: bool,
    pub range: BpmRange,
}

impl Default for ImportAnalysis {
    fn default() -> Self {
        Self {
            enabled: true,
            level: true,
            key: true,
            tempo: true,
            range: BpmRange::default(),
        }
    }
}

impl ImportAnalysis {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn valid(&self) -> bool {
        self.range.valid() && (self.tempo || self.key || self.level)
    }

    pub fn fields(&self) -> Options {
        Options {
            key: self.key,
            level: self.level,
            tempo: self.tempo,
            range: self.range,
            ..Options::default()
        }
    }

    // Only the fields and range persist. Replacement consent never
    // carries over to another track or an automatic import.
    pub fn save_fields(&mut self, options: Options) {
        self.level = options.level;
        self.key = options.key;
        self.tempo = options.tempo;
        if options.tempo {
            self.range = options.range;
        }
    }

    pub(super) fn request(&self, row: &Row) -> Option<Request> {
        if self.is_default()
            && !row.grid_locked
            && row.timing == super::timing::Timing::default()
            && row.bpm.is_none()
            && row.key.is_none()
        {
            return None;
        }
        let analyze = self.enabled && !row.grid_locked;
        let tempo = analyze
            && self.tempo
            && row.bpm.is_none()
            && row.timing == super::timing::Timing::default()
            && row.previous_timing.is_none();
        Some(Request {
            original: None,
            level: analyze && self.level && row.level.is_none(),
            tempo: tempo.then_some(self.range),
            key: analyze && self.key && row.key.is_none(),
        })
    }
}
