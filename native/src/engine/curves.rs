use super::{Engine, level};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MixerSettings {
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
    pub fn valid(self) -> bool {
        !(self.power && self.equal_power)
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
        power: true,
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
