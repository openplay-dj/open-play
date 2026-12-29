use super::Studio;
use crate::{library::Row, loudness::Level};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoGain {
    pub enabled: bool,
    pub reference: u8,
}

impl Default for AutoGain {
    fn default() -> Self {
        Self {
            enabled: false,
            reference: 92,
        }
    }
}

impl AutoGain {
    pub fn valid(self) -> bool {
        (89..=98).contains(&self.reference)
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn base(self, level: Option<Level>) -> Option<f32> {
        let level = level?;
        let target = f64::from(self.reference) - 107.;
        let correction = (target - level.lufs?) as f32;
        // Limit automatic boosts only. Manual changes and the mix bus can still clip.
        let headroom = (-1. - 20. * level.peak.log10()).max(0.);
        Some(correction.clamp(-24., 24.).min(headroom))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackGain {
    manual: f32,
    offset: f32,
    pending: bool,
}

impl TrackGain {
    pub fn valid(self) -> bool {
        self.manual.abs() <= 24. && self.offset.abs() <= 48.
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Row {
    pub(super) fn record_level(&mut self, level: Level, settings: AutoGain) {
        self.level = Some(level);
        if self.gain.pending
            && let Some(base) = settings.base(self.level)
        {
            self.gain.offset = self.gain.manual - base;
            self.gain.pending = false;
        }
    }

    pub(super) fn effective_gain(&self, settings: AutoGain) -> f32 {
        if settings.enabled
            && let Some(base) = settings.base(self.level)
        {
            return (base + self.gain.offset).clamp(-24., 24.);
        }
        self.gain.manual
    }
}

pub struct Info {
    pub db: f32,
    pub lufs: Option<f64>,
    pub peak: Option<f32>,
    pub base: Option<f32>,
    pub auto: bool,
    pub reference: u8,
}

impl Studio {
    pub fn gain_info(&self, d: usize) -> Option<Info> {
        let row = &self.library.rows[self.timing_row(d)?];
        let settings = self.library.auto_gain;
        Some(Info {
            db: self.audio.edit(|e| e.decks[d].track_gain_db),
            lufs: row.level.and_then(|l| l.lufs),
            peak: row.level.map(|l| l.peak),
            base: settings.base(row.level),
            auto: settings.enabled,
            reference: settings.reference,
        })
    }

    pub fn set_track_gain(&mut self, d: usize, db: f32) {
        let Some(i) = self.timing_row(d) else { return };
        if !db.is_finite() {
            return;
        }
        let settings = self.library.auto_gain;
        let row = self.library.edit_row(i);
        let db = db.clamp(-24., 24.);
        if settings.enabled
            && let Some(base) = settings.base(row.level)
        {
            row.gain.offset = db - base;
            row.gain.pending = false;
        } else {
            row.gain.manual = db;
            row.gain.pending = settings.enabled;
        }
        self.update_gains(Some(i));
    }

    pub fn reset_auto_gain(&mut self, d: usize) {
        let Some(i) = self.timing_row(d) else { return };
        let row = self.library.edit_row(i);
        row.gain.offset = 0.;
        row.gain.pending = false;
        self.update_gains(Some(i));
    }

    pub fn set_auto_gain(&mut self, enabled: bool, reference: u8) {
        let settings = AutoGain { enabled, reference };
        if settings.valid() && settings != self.library.auto_gain {
            self.library.auto_gain = settings;
            self.update_gains(None);
        }
    }

    pub fn set_master(&mut self, volume: f32, db: f32) {
        let mut settings = self.library.mixer.settings;
        settings.master_volume = volume;
        settings.master_db = db;
        if !settings.valid() || settings == self.library.mixer.settings {
            return;
        }
        self.audio.edit(|e| e.apply_mixer(settings));
        self.library.mixer.settings = settings;
        self.defer_gain_save();
    }

    pub fn gain_pointer(&mut self, down: bool) {
        if self.gain_pointer_down && !down && self.gain_changed.is_some() {
            self.mark_settings_dirty();
        }
        self.gain_pointer_down = down;
    }

    // Only explicit user adjustments affect decks already on air.
    fn update_gains(&mut self, only: Option<usize>) {
        let values = self.loaded.each_ref().map(|path| {
            let i = self.library.index(path.as_ref()?)?;
            only.is_none_or(|index| i == index)
                .then(|| self.library.rows[i].effective_gain(self.library.auto_gain))
        });
        self.audio.edit(|engine| {
            for (deck, db) in engine.decks.iter_mut().zip(values) {
                if let Some(db) = db {
                    deck.track_gain_db = db;
                }
            }
        });
        self.defer_gain_save();
    }

    fn defer_gain_save(&mut self) {
        self.batch_dirty = true;
        self.gain_changed = Some(std::time::Instant::now());
    }
}

#[test]
fn track_gain_reference_and_peak_limit() {
    let settings = AutoGain::default();
    for (lufs, peak, db) in [
        (-24., 0.2, 9.),
        (-15., 0.7, 0.),
        (-9., 1., -6.),
        (-24., 1., 0.),
    ] {
        assert_eq!(
            settings.base(Some(Level {
                lufs: Some(lufs),
                peak
            })),
            Some(db)
        );
    }
    assert_eq!(settings.base(None), None);
}
