use super::Engine;

pub(super) fn level(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 4.)
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MixerSettings {
    pub master_volume: f32,
    pub master_db: f32,
    pub master_headroom: bool,
    pub mono: bool,
    pub boost_12_db: bool,
    pub filters: bool,
    pub reverse: bool,
    pub disabled: bool,
    pub equal_power: bool,
    pub power: bool,
    pub amount: f32,
    pub upfader: f32,
}

impl Default for MixerSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.7,
            master_db: 0.,
            master_headroom: false,
            mono: false,
            boost_12_db: false,
            filters: false,
            reverse: false,
            disabled: false,
            equal_power: false,
            power: false,
            amount: 0.5,
            upfader: 0.5,
        }
    }
}

impl MixerSettings {
    pub fn eq_boost(self) -> f32 {
        if self.boost_12_db { 12. } else { 6. }
    }

    pub(super) fn bounded_eq(self, db: f32) -> f32 {
        if db.is_finite() {
            db.clamp(-24., self.eq_boost())
        } else {
            0.
        }
    }

    pub fn valid(self) -> bool {
        !(self.power && self.equal_power)
            && (0.0..=1.).contains(&self.master_volume)
            && (-12.0..=12.).contains(&self.master_db)
            && (0.0..=1.).contains(&self.amount)
            && (0.0..=1.).contains(&self.upfader)
    }
    pub(super) fn upfader_gain(self, gain: f32) -> f32 {
        let gain = level(gain).min(1.);
        if self.upfader == 0.5 {
            gain
        } else {
            gain.powf(4_f32.powf(1. - 2. * self.upfader))
        }
    }
}

// Match prototype/mixer-curves.js for Linear and Power. Constant power stays available.
impl Engine {
    pub fn apply_mixer(&mut self, settings: MixerSettings) {
        if settings.boost_12_db != self.mixer.boost_12_db {
            // Preserve knob angles, including C/D when the two-deck view is open.
            let ratio = settings.eq_boost() / self.mixer.eq_boost();
            for deck in &mut self.decks {
                for db in &mut deck.eq {
                    let before = self.mixer.bounded_eq(*db);
                    *db = if before > 0. { before * ratio } else { before };
                }
            }
        }
        self.master = settings.master_volume;
        self.mixer = settings;
    }

    pub(super) fn crossfader_levels(&self) -> [f32; 2] {
        let s = self.mixer;
        if s.disabled {
            return [1.; 2];
        }
        let mut x = if self.crossfade.is_finite() {
            self.crossfade.clamp(-1., 1.)
        } else {
            0.
        };
        if s.reverse {
            x = -x;
        }
        if s.equal_power {
            let (right, left) = ((x + 1.) * std::f32::consts::FRAC_PI_4).sin_cos();
            return [left.max(0.), right];
        }
        let sides = [(1. - x) * 0.5, (1. + x) * 0.5];
        if s.power {
            let exp = 2_f32.powf(1. - 2. * s.amount);
            sides.map(|t| t.powf(exp))
        } else {
            let span = (1. - s.amount).max(0.02);
            sides.map(|t| (t / span).min(1.))
        }
    }
}

#[cfg(test)]
#[test]
fn mixer_curve_and_d_assignment_survive_reopening_without_live_levels() {
    use super::Route;
    use crate::studio::Studio;
    let path = std::env::temp_dir().join(format!("openplay-curve-{}.json", std::process::id()));
    assert!(!path.exists());
    let settings = MixerSettings {
        master_volume: 0.5,
        master_db: -6.,
        power: true,
        mono: true,
        boost_12_db: true,
        amount: 0.,
        reverse: true,
        upfader: 0.25,
        filters: true,
        ..Default::default()
    };
    {
        let mut app = Studio::new(4, Some(path.clone()), false).unwrap();
        app.mixer_settings(settings);
        app.set_route(3, Route::Thru);
        app.audio.edit(|e| e.decks[3].filter = 0.75);
    }
    let app = Studio::new(4, Some(path.clone()), false).unwrap();
    let result = app.audio.edit(|e| {
        e.crossfade = 0.5;
        let levels = e.crossfader_levels();
        let mixer = e.mixer;
        assert_eq!(e.master, settings.master_volume);
        e.mixer.disabled = true;
        (
            mixer,
            levels,
            e.crossfader_levels(),
            e.decks[3].route,
            e.decks[3].filter,
        )
    });
    drop(app);
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        result,
        (settings, [0.5625, 0.0625], [1.; 2], Route::Thru, 0.)
    );
    assert_eq!(settings.upfader_gain(0.5), 0.25);
}

#[test]
fn eq_range_keeps_angles_and_ramps_master_and_cue() {
    let mut e = Engine {
        master: 1.,
        cue_mix: 0.,
        ..Default::default()
    };
    let standard = MixerSettings {
        master_volume: e.master,
        ..e.mixer
    };
    let wide = MixerSettings {
        boost_12_db: true,
        ..standard
    };
    for d in &mut e.decks {
        d.eq = [-24., 0., 3.];
    }
    let d = &mut e.decks[3];
    d.load(super::tests::track(8000, 120., |_| [0.1; 2]));
    d.gain = 1.;
    d.headphone = true;
    d.eq = [12.; 3]; // A stale boost must be bounded by the current range.
    d.toggle();
    let mut out = vec![[0.; 2]; 1600];
    let mut cue = out.clone();
    e.render_with_cue(&mut out, &mut cue, 8000);
    // DC sees the low shelf alone. The knob range changes immediately,
    // but the audio follows the original 15 ms gain time constant.
    let at = |db: f32| 0.1 * 10_f32.powf(db / 20.);
    assert!((out[1599][0] - at(6.)).abs() < 1e-5);
    e.apply_mixer(wide);
    for d in &e.decks[..3] {
        assert_eq!(d.eq, [-24., 0., 6.]);
    }
    assert_eq!(e.decks[3].eq, [12.; 3]);
    e.render_with_cue(&mut out, &mut cue, 8000);
    assert_eq!(out, cue);
    assert!((out[0][0] - at(6.)).abs() < 0.001);
    assert!((out[119][0] - at(6. + 6. * (1. - (-1_f32).exp()))).abs() < 0.012);
    assert!((out[1599][0] - at(12.)).abs() < 1e-5);
    assert!(
        out.windows(2)
            .all(|pair| (pair[1][0] - pair[0][0]).abs() < 0.003)
    );
    e.apply_mixer(standard);
    assert_eq!(e.decks[3].eq, [6.; 3]);
    for d in &e.decks[..3] {
        assert_eq!(d.eq, [-24., 0., 3.]);
    }
}

#[test]
fn master_output_combines_volume_and_trim_only_on_the_main_bus() {
    let legacy: MixerSettings = serde_json::from_str(r#"{"filters":true}"#).unwrap();
    assert_eq!((legacy.master_volume, legacy.master_db), (0.7, 0.));
    let mut settings = MixerSettings {
        master_volume: 0.5,
        master_db: -6.,
        ..Default::default()
    };
    assert!(settings.valid());
    for (master_volume, master_db) in [(1.1, 0.), (-0.1, 0.), (0., -13.), (1., 13.)] {
        assert!(
            !MixerSettings {
                master_volume,
                master_db,
                ..settings
            }
            .valid()
        );
    }

    let mut engine = Engine {
        cue_mix: 0.,
        ..Default::default()
    };
    engine.apply_mixer(settings);
    let deck = &mut engine.decks[3];
    deck.load(super::tests::track(8000, 120., |_| [0.25, -0.5]));
    deck.headphone = true;
    deck.gain = 1.;
    deck.toggle();
    let mut main = [[0.; 2]; 32];
    let mut cue = main;
    engine.render_with_cue(&mut main, &mut cue, 8000);
    let expected = 0.5 * 10_f32.powf(-6. / 20.);
    assert!((engine.master_peak - 0.5 * expected).abs() < 1e-6);
    assert_eq!(main[31], [0.25 * expected, -0.5 * expected]);
    assert_eq!(engine.peaks[3], 0.5);
    assert_eq!(cue[31], [0.25, -0.5]);

    settings.master_volume = 0.;
    engine.apply_mixer(settings);
    for block in 0..2 {
        engine.render_with_cue(&mut main, &mut cue, 8000);
        for (i, frame) in main.iter().enumerate() {
            let at = (block * 32 + i + 1).min(40);
            let ramp = 1. - at as f32 / 40.;
            assert!((frame[1] + 0.5 * expected * ramp).abs() < 1e-6);
            assert_eq!(cue[i], [0.25, -0.5]);
        }
    }
    assert_eq!(main[31], [0.; 2]);
    assert_eq!(engine.peaks[3], 0.5);
}
