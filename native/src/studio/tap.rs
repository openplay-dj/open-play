#[derive(Default)]
pub struct TapTempo {
    rate: Option<f64>,
    last_seen: Option<f64>,
    last_tap: f64,
    anchor: Option<f64>,
    intervals: [f64; 5],
    count: usize,
}

impl TapTempo {
    /// A first tap arms the clock. Ignored taps never replace the deck's saved BPM.
    pub fn tap(&mut self, time_ms: f64, rate: f64) -> Result<Option<f64>, &'static str> {
        if !rate.is_finite() || rate <= 0. {
            return Err("Tap Tempo needs a valid playback rate.");
        }
        if self.rate.is_none_or(|old| (old - rate).abs() > 1e-7) {
            *self = Self {
                rate: Some(rate),
                ..Self::default()
            };
        }
        if !time_ms.is_finite() || time_ms < 0. || self.last_seen.is_some_and(|t| time_ms <= t) {
            return Err("Tap ignored. Use increasing timestamps.");
        }
        let elapsed = time_ms - self.last_tap;
        let idle = (self.anchor.unwrap_or(0.) * 4.5).max(8000.);
        // Outliers advance the monotonicity check, not the last accepted beat.
        if self.last_seen.replace(time_ms).is_none() || elapsed > idle {
            self.last_tap = time_ms;
            self.anchor = None;
            self.count = 0;
            return Ok(None);
        }
        let interval = if let Some(anchor) = self.anchor {
            let nearest = [0.25, 0.5, 1., 2., 4.]
                .into_iter()
                .map(|factor| elapsed / factor)
                .min_by(|a, b| (a - anchor).abs().total_cmp(&(b - anchor).abs()))
                .unwrap();
            if !(150.0..=3000.).contains(&nearest) || (nearest / anchor - 1.).abs() > 0.25 {
                return Err("Tap ignored. Keep a steady rhythm.");
            }
            nearest
        } else {
            if !(150.0..=3000.).contains(&elapsed) {
                self.last_tap = time_ms;
                return Err("Tap interval out of range. Tap again to set the tempo.");
            }
            self.anchor = Some(elapsed);
            elapsed
        };
        self.last_tap = time_ms;
        if self.count == self.intervals.len() {
            self.intervals.rotate_left(1);
        } else {
            self.count += 1;
        }
        self.intervals[self.count - 1] = interval;
        let mut sorted = self.intervals;
        sorted[..self.count].sort_unstable_by(f64::total_cmp);
        let median = (sorted[(self.count - 1) / 2] + sorted[self.count / 2]) / 2.;
        let bpm = (60_000. / median / rate).clamp(1., 999.);
        Ok(Some((bpm * 100.).round() / 100.))
    }
}

#[test]
fn deck_tap_trace_folds_subdivisions_and_rearms_on_rate_change() {
    let mut clock = TapTempo::default();
    assert_eq!(clock.tap(1000., 1.), Ok(None));
    for t in [1480., 1600., 1840., 2800., 4720.] {
        assert_eq!(clock.tap(t, 1.), Ok(Some(125.)));
    }
    assert!(clock.tap(4750., 1.).is_err());
    assert!(clock.tap(4750., 1.).is_err());
    for t in [5200., 5650., 6110.] {
        assert_eq!(clock.tap(t, 1.), Ok(Some(125.)));
    }
    for t in [6580., 7080., 8110.] {
        assert_eq!(clock.tap(t, 1.), Ok(Some(127.66)));
    }
    assert_eq!(clock.tap(16111., 1.), Ok(None));
    assert!(clock.tap(16120., 1.).is_err());
    assert_eq!(clock.tap(16620., 1.), Ok(Some(120.)));
    assert_eq!(clock.tap(17120., 1.1), Ok(None));
    assert_eq!(clock.tap(17620., 1.1), Ok(Some(109.09)));
}

impl super::Studio {
    pub fn set_grid_lock(&mut self, row: usize, locked: bool) {
        for d in 0..4 {
            if self.timing_row(d) == Some(row) {
                self.taps[d] = TapTempo::default();
            }
        }
        self.library.edit_row(row).grid_locked = locked;
        self.mark_settings_dirty();
        self.save();
    }

    pub fn tap_bpm(&mut self, d: usize, at: std::time::Instant) -> Option<f64> {
        let time_ms = at.duration_since(self.tap_epoch).as_secs_f64() * 1000.;
        let row = self.timing_row(d)?;
        if self.pending[d].is_some() || self.library.rows[row].grid_locked {
            self.taps[d] = TapTempo::default();
            self.message = "Finish loading and unlock this beat grid to tap.".into();
            return None;
        }
        let (rate, seconds, origin) = self.audio.edit(|e| {
            let deck = &e.decks[d];
            let t = deck.track.as_ref()?;
            let hz = t.rate as f64;
            let at = deck.position / hz;
            let origin = t.grid.as_ref().map_or(at, |grid| grid.frame_at(0.) / hz);
            Some((deck.rate * (1. + deck.bend), at, origin))
        })?;
        let bpm = match self.taps[d].tap(time_ms, rate) {
            Ok(Some(bpm)) if (30.0..=300.).contains(&bpm) => bpm,
            result => {
                self.message = match result {
                    Ok(None) => "Tap again on the next beat.",
                    Ok(Some(_)) => "Source tempo outside 30–300 BPM. Grid unchanged.",
                    Err(reason) => reason,
                }
                .into();
                return None;
            }
        };
        // Preserve the original beat origin and any manually marked sections.
        let mut next = self.library.rows[row].timing.clone();
        let shift = next.shift;
        if let Some(marker) = next
            .markers
            .iter_mut()
            .rev()
            .find(|m| m.seconds + shift <= seconds)
        {
            marker.bpm = bpm;
        } else {
            if next.fixed.is_none() {
                next.anchor = origin.max(0.);
            }
            next.detected_scale = None;
            next.fixed = Some(bpm);
        }
        if next != self.library.rows[row].timing {
            if next.fixed == self.library.rows[row].timing.fixed {
                self.adjust_grid(d, next.clone());
            } else {
                self.change_grid(d, next.clone());
            }
            if self.library.rows[row].timing != next {
                return None;
            }
        }
        self.message = format!("Tapped source tempo {bpm:.2} BPM");
        Some(bpm)
    }
}
