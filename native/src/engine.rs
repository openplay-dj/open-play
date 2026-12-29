mod mixer;

use crate::media::Track;
use mixer::Mixer;
use std::sync::Arc;

pub struct Engine {
    pub decks: [Deck; 4],
    pub crossfade: f32,
    pub master: f32,
    pub peaks: [f32; 4],
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            decks: Default::default(),
            crossfade: 0.,
            master: 0.7,
            peaks: [0.; 4],
        }
    }
}

fn level(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 4.)
    } else {
        0.
    }
}

impl Engine {
    pub fn render(&mut self, output: &mut [[f32; 2]], sample_rate: u32) {
        output.fill([0.; 2]);
        self.peaks.fill(0.);
        if sample_rate == 0 || output.is_empty() {
            return;
        }
        let poles =
            [250., 4000.].map(|hz| 1. - (-std::f32::consts::TAU * hz / sample_rate as f32).exp());
        let x = if self.crossfade.is_finite() {
            self.crossfade.clamp(-1., 1.)
        } else {
            0.
        };
        // Open Play's default linear curve leaves both sides at unity in the center.
        let sides = [(1. - x).min(1.), (1. + x).min(1.)];
        for (index, deck) in self.decks.iter_mut().enumerate() {
            if !deck.playing {
                continue;
            }
            let Some(track) = &deck.track else {
                deck.pause();
                continue;
            };
            if track.rate == 0 || !deck.rate.is_finite() || deck.rate <= 0. {
                deck.pause();
                continue;
            }
            let step = deck.rate * (1. + deck.bend) * track.rate as f64 / sample_rate as f64;
            let len = track.samples.len();
            let bus = level(self.master) * sides[index % 2];
            deck.mixer
                .prepare(level(deck.gain), deck.eq, bus, sample_rate);
            for frame in output.iter_mut() {
                if !(0.0..len as f64).contains(&deck.position) {
                    break;
                }
                let i = deck.position as usize;
                let frac = (deck.position - i as f64) as f32;
                let a = track.samples[i];
                let b = track.samples[(i + 1).min(len - 1)];
                let input = std::array::from_fn(|ch| {
                    let sample = a[ch] + (b[ch] - a[ch]) * frac;
                    if sample.is_finite() {
                        sample.clamp(-16., 16.)
                    } else {
                        0.
                    }
                });
                deck.mixer.mix(input, frame, poles, &mut self.peaks[index]);
                deck.position += step;
            }
            if !(0.0..len as f64).contains(&deck.position) {
                deck.position = len as f64;
                deck.playing = false;
                deck.bend = 0.;
                deck.mixer = Mixer::default();
            }
        }
        for sample in output.iter_mut().flatten() {
            *sample = sample.clamp(-1., 1.);
        }
    }
}

pub struct Deck {
    pub track: Option<Arc<Track>>,
    pub position: f64,
    pub playing: bool,
    pub rate: f64,
    pub bend: f64,
    pub gain: f32,
    pub eq: [f32; 3],
    cue: f64,
    audition: bool,
    mixer: Mixer,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            track: None,
            position: 0.,
            playing: false,
            rate: 1.,
            bend: 0.,
            gain: 0.8,
            eq: [0.; 3],
            cue: 0.,
            audition: false,
            mixer: Mixer::default(),
        }
    }
}

impl Deck {
    fn frames(&self) -> f64 {
        self.track.as_ref().map_or(0., |t| t.samples.len() as f64)
    }

    pub fn load(&mut self, track: Arc<Track>) {
        self.stop();
        self.track = Some(track);
        self.rate = 1.;
        self.cue = 0.;
    }

    pub fn toggle(&mut self) {
        if self.playing {
            if self.audition {
                self.audition = false;
            } else {
                self.pause();
            }
        } else if self.frames() > 0. {
            self.audition = false;
            if self.position >= self.frames() {
                self.position = 0.;
            }
            self.playing = true;
        }
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.bend = 0.;
        self.audition = false;
        self.mixer = Mixer::default();
    }

    pub fn stop(&mut self) {
        self.pause();
        self.position = 0.;
    }

    pub fn seek(&mut self, fraction: f64) {
        if !fraction.is_finite() {
            return;
        }
        self.position = fraction.clamp(0., 1.) * self.frames();
        self.audition = false;
        self.mixer = Mixer::default();
        if self.position >= self.frames() {
            self.playing = false;
        }
    }

    pub fn cue_down(&mut self) {
        if self.audition || self.frames() == 0. {
            return;
        }
        if self.playing || self.position >= self.frames() {
            self.pause();
            self.position = self.cue;
        } else if self.position != self.cue {
            self.cue = self.position;
        } else {
            self.audition = true;
            self.playing = true;
        }
    }

    pub fn cue_up(&mut self) {
        if self.audition {
            self.pause();
            self.position = self.cue;
        }
    }

    pub fn cue_fraction(&self) -> f64 {
        self.cue / self.frames().max(1.)
    }

    pub fn fraction(&self) -> f64 {
        self.position / self.frames().max(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_decks_cue_latch_and_end() {
        let track = Arc::new(Track {
            samples: vec![[0.25, 0.], [0.25, -0.25], [0.25, 0.], [0.25, 0.]],
            rate: 24_000,
            overview: vec![],
        });
        let mut engine = Engine {
            crossfade: -1.,
            master: 1.,
            ..Engine::default()
        };
        for deck in &mut engine.decks {
            deck.load(track.clone());
            deck.gain = 1.;
            deck.toggle();
        }
        engine.decks[2].gain = 0.5;
        let mut output = [[0.; 2]; 2];
        engine.render(&mut output, 48_000);
        assert_eq!(output, [[0.375, 0.], [0.375, -0.1875]]);
        assert_eq!(engine.peaks, [0.25, 0.25, 0.125, 0.25]);
        for deck in &mut engine.decks {
            deck.pause();
            assert_eq!(deck.fraction(), 0.25);
        }
        engine.crossfade = 1.;
        let d = &mut engine.decks[3];
        d.seek(0.5);
        d.cue_down();
        d.cue_up();
        assert_eq!(d.cue_fraction(), 0.5);
        d.cue_down();
        engine.render(&mut output, 48_000);
        assert_eq!(output, [[0.25, 0.]; 2]);
        let d = &mut engine.decks[3];
        d.cue_up();
        assert!(!d.playing);
        assert_eq!(d.fraction(), 0.5);
        d.cue_down();
        d.toggle();
        d.cue_up();
        assert!(d.playing);
        let mut tail = [[1.; 2]; 5];
        engine.render(&mut tail, 48_000);
        assert_eq!(tail[..4], [[0.25, 0.]; 4]);
        assert_eq!(tail[4], [0.; 2]);
        let d = &mut engine.decks[3];
        assert!(!d.playing);
        assert_eq!(d.fraction(), 1.);
        d.cue_down();
        d.cue_down();
        assert!(d.playing);
        d.load(track);
        d.toggle();
        d.cue_up();
        assert!(d.playing);
    }
}
