use super::{Deck, Engine, level};

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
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

impl Engine {
    pub(super) fn crossfader_levels(&self) -> [f32; 2] {
        let x = if self.crossfade.is_finite() {
            self.crossfade.clamp(-1., 1.)
        } else {
            0.
        };
        if self.equal_power {
            let (right, left) = ((x + 1.) * std::f32::consts::FRAC_PI_4).sin_cos();
            [left.max(0.), right]
        } else {
            // The original linear curve leaves both sides at unity in the center.
            [(1. - x).min(1.), (1. + x).min(1.)]
        }
    }
}

impl Deck {
    pub(super) fn prepare_mixer(
        &mut self,
        index: usize,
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
            master * self.route.side(index).map_or(1., |side| sides[side])
        };
        self.mixer
            .pfl
            .target([if self.headphone { trim } else { 0. }], sample_rate);
        self.mixer
            .prepare(level(self.gain) * trim, self.eq, bus, sample_rate);
    }
}

#[derive(Default)]
pub(super) struct Mixer {
    pfl: super::monitor::Ramp<1>,
    low: [f32; 2],
    upper: [f32; 2],
    current: [f32; 5],
    target: [f32; 5],
    remaining: u32,
    ready: bool,
}

impl Mixer {
    fn prepare(&mut self, gain: f32, eq: [f32; 3], bus: f32, sample_rate: u32) {
        let [low, mid, high] = eq.map(|db| {
            let db = if db.is_finite() {
                db.clamp(-24., 12.)
            } else {
                0.
            };
            10_f32.powf(db / 20.)
        });
        let target = [gain, low, mid, high, bus];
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
        pole: [f32; 2],
        peak: &mut f32,
    ) {
        // One 5 ms ramp per stereo frame, carried across render calls.
        if self.remaining > 0 {
            for (value, target) in self.current.iter_mut().zip(self.target) {
                *value += (target - *value) / self.remaining as f32;
            }
            self.remaining -= 1;
        }
        let [gain, low, mid, high, bus] = self.current;
        let [pfl] = self.pfl.next();
        for (i, x) in input.into_iter().enumerate() {
            self.low[i] += pole[0] * (x - self.low[i]);
            self.upper[i] += pole[1] * (x - self.upper[i]);
            // Complementary bands sum to the source exactly at neutral EQ.
            let filtered = mid * x + (low - mid) * self.low[i] + (high - mid) * (x - self.upper[i]);
            if let Some(ref mut cue) = phones {
                cue[i] += pfl * filtered;
            }
            let y = gain * filtered;
            *peak = peak.max(y.abs());
            output[i] += bus * y;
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
    e.equal_power = true;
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
