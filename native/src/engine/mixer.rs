use super::Deck;
#[cfg(test)]
use super::Engine;

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum Route {
    #[default]
    Auto,
    Left,
    Right,
    Thru,
}

impl Route {
    pub fn side(self, index: usize) -> Option<usize> {
        match self {
            Self::Auto => Some(index % 2),
            Self::Left => Some(0),
            Self::Right => Some(1),
            Self::Thru => None,
        }
    }
}

impl Deck {
    pub(super) fn prepare_mixer(
        &mut self,
        index: usize,
        settings: super::MixerSettings,
        sides: [f32; 2],
        master: f32,
        sample_rate: u32,
    ) {
        let trim = if self.trim_db.is_finite() {
            10_f32.powf(self.trim_db.clamp(-12., 12.) / 20.)
        } else {
            1.
        };
        // Meter the channel after its fader, before mute and master routing.
        let bus = if self.muted {
            0.
        } else {
            self.route.side(index).map_or(1., |side| sides[side])
        };
        self.mixer
            .filter
            .prepare(if settings.filters { self.filter } else { 0. }, sample_rate);
        self.mixer
            .pfl
            .target([if self.headphone { trim } else { 0. }], sample_rate);
        self.mixer.prepare(
            settings.upfader_gain(self.gain) * trim,
            self.eq,
            [master * bus, bus],
            sample_rate,
        );
    }
}

#[derive(Default)]
pub(super) struct Mixer {
    pub(super) last_input: [f32; 2],
    filter: super::filter::Filter,
    pfl: super::monitor::Ramp<1>,
    low: [f32; 2],
    upper: [f32; 2],
    current: [f32; 6],
    target: [f32; 6],
    remaining: u32,
    ready: bool,
}

impl Mixer {
    fn prepare(&mut self, gain: f32, eq: [f32; 3], bus: [f32; 2], sample_rate: u32) {
        let [low, mid, high] = eq.map(|db| {
            let db = if db.is_finite() {
                db.clamp(-24., 12.)
            } else {
                0.
            };
            10_f32.powf(db / 20.)
        });
        let target = [gain, low, mid, high, bus[0], bus[1]];
        if !self.ready {
            self.current = target;
            self.target = target;
            self.ready = true;
        } else if self.target != target {
            self.target = target;
            self.remaining = (sample_rate / 200).max(1);
        }
    }

    pub fn mix(
        &mut self,
        input: [f32; 2],
        output: &mut [f32; 2],
        mut phones: Option<&mut [f32; 2]>,
        mut mix: Option<&mut [f32; 2]>,
        pole: [f32; 2],
        peak: &mut f32,
    ) {
        self.last_input = input;
        // One 5 ms ramp per stereo frame, carried across render calls.
        if self.remaining > 0 {
            for (value, target) in self.current.iter_mut().zip(self.target) {
                *value += (target - *value) / self.remaining as f32;
            }
            self.remaining -= 1;
        }
        let [gain, low, mid, high, bus, pre] = self.current;
        let [pfl] = self.pfl.next();
        let equalized = std::array::from_fn(|i| {
            let x = input[i];
            self.low[i] += pole[0] * (x - self.low[i]);
            self.upper[i] += pole[1] * (x - self.upper[i]);
            // Complementary bands sum to the source exactly at neutral EQ.
            mid * x + (low - mid) * self.low[i] + (high - mid) * (x - self.upper[i])
        });
        for (i, filtered) in self.filter.process(equalized).into_iter().enumerate() {
            if let Some(ref mut cue) = phones {
                cue[i] += pfl * filtered;
            }
            let y = gain * filtered;
            *peak = peak.max(y.abs());
            output[i] += bus * y;
            if let Some(ref mut recording) = mix {
                recording[i] += pre * y;
            }
        }
    }
}

#[cfg(test)]
#[test]
fn routing_and_mute_ramp_without_interrupting_a_synced_channel() {
    use super::tests::track;
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    e.decks[0].load(track(8000, 120., |_| [0.; 2]));
    e.decks[1].load(track(8000, 120., |_| [0.25; 2]));
    for d in &mut e.decks[..2] {
        d.toggle();
    }
    e.sync(1).unwrap();
    e.decks[1].gain = 0.5;
    e.decks[1].trim_db = 6.0206;
    let mut block = [[0.; 2]; 40];
    e.render(&mut block, 8000);
    assert!((block[39][0] - 0.25).abs() < 1e-6);
    e.mixer.equal_power = true;
    e.render(&mut block, 8000);
    assert!((block[39][0] - 0.25 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    e.crossfade = -1.;
    e.render(&mut block, 8000);
    assert_eq!(block[39], [0.; 2]);
    e.decks[1].route = Route::Thru;
    e.render(&mut block, 8000);
    assert!((block[39][0] - 0.25).abs() < 1e-6);
    e.decks[1].muted = true;
    e.render(&mut block[..17], 8000);
    e.render(&mut block[17..], 8000);
    for (i, sample) in block.iter().enumerate() {
        assert!((sample[0] - 0.25 * (39 - i) as f32 / 40.).abs() < 1e-6);
    }
    assert!(e.peaks[1] > 0.24 && e.decks[1].synced);
    assert_eq!(e.decks[0].position, 200.);
    assert!((e.decks[1].position - 200.).abs() < 1e-6);
    e.decks[1].pause();
    drop(e.decks[1].unload().unwrap());
    let d = &e.decks[1];
    assert!(d.muted && d.route == Route::Thru && d.trim_db == 6.0206);
}

#[cfg(test)]
#[test]
fn filter_bus_is_shared_by_pre_fader_cue_and_master_until_bypass() {
    let mut e = Engine {
        master: 1.,
        cue_mix: 0.,
        ..Default::default()
    };
    let d = &mut e.decks[3];
    d.load(super::tests::track(48000, 120., |_| [0.25, -0.125]));
    d.headphone = true;
    d.gain = 1.;
    d.filter = 0.75;
    d.toggle();
    e.mixer.filters = true;
    let mut main = [[0.; 2]; 2048];
    let mut cue = main;
    e.render_with_cue(&mut main, &mut cue, 48000);
    assert_eq!(main, cue);
    assert!(main[2047][0].abs() < 1e-6);
    e.mixer.filters = false;
    e.render_with_cue(&mut main, &mut cue, 48000);
    assert_eq!(main, cue);
    assert_eq!(main[2047], [0.25, -0.125]);
    assert_eq!(e.decks[3].filter, 0.75);
    e.decks[3].gain = 0.;
    e.render_with_cue(&mut main, &mut cue, 48000);
    assert_eq!(main[2047], [0.; 2]);
    assert_eq!(cue[2047], [0.25, -0.125]);
}
