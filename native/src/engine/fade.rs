use super::{Deck, pitch, render::read};
pub(super) struct Fade {
    reader: pitch::Reader,
    lock: bool,
    ratio: f64,
    position: f64,
    rate: f64,
    mix: f64,
    held: Option<[f32; 2]>,
    bounds: Option<super::LoopRegion>,
}

impl Fade {
    pub(super) fn seam(input: [f32; 2]) -> Self {
        Self {
            held: Some(input),
            ..Self::new(0., 0.)
        }
    }

    pub(super) fn from_out(samples: &[[f32; 2]], end: f64) -> Self {
        Self::seam(read(samples, end.ceil() - 1.))
    }

    pub(super) fn leaving(deck: &Deck) -> Self {
        let rate = deck.rate * (1. + deck.bend);
        let mut head = if deck.reverse {
            Self::new(deck.position - 1., -rate)
        } else {
            Self::new(deck.position, rate)
        };
        // Preserve the outgoing window even when the new transport exits it.
        head.reader = deck.reader;
        head.lock = deck.key_lock;
        head.ratio = deck.pitch_ratio;
        head.bounds = deck.region.filter(|r| deck.position >= r.start);
        head
    }

    pub(super) fn apply(
        &mut self,
        input: &mut [f32; 2],
        samples: &[[f32; 2]],
        scale: f64,
        sample_rate: u32,
    ) -> bool {
        let settings = pitch::Settings {
            rate: sample_rate,
            scale,
            lock: self.lock,
            ratio: self.ratio,
        };
        let old = self.sample(samples, settings);
        *input = std::array::from_fn(|ch| old[ch] + (input[ch] - old[ch]) * self.mix as f32);
        self.position += self.rate * scale;
        let hz = if self.held.is_some() { 1000. } else { 200. };
        self.mix += hz / sample_rate as f64;
        self.mix >= 1.
    }

    fn sample(&mut self, samples: &[[f32; 2]], settings: pitch::Settings) -> [f32; 2] {
        let step = self.rate * settings.scale;
        if let Some(held) = self.held {
            return held;
        }
        if let Some(region) = self.bounds {
            let len = region.end.ceil() as usize;
            let at = self.position.max(region.start).min((len - 1) as f64);
            return self
                .reader
                .sample(&samples[..len], at, region.start, step, settings);
        }
        self.reader
            .sample(samples, self.position.max(0.), 0., step, settings)
    }

    fn new(position: f64, rate: f64) -> Self {
        Self {
            reader: Default::default(),
            lock: false,
            ratio: 1.,
            position,
            rate,
            mix: 0.,
            held: None,
            bounds: None,
        }
    }
}
