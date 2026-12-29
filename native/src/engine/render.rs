use super::{Deck, Engine, level};

pub(super) struct Fade {
    position: f64,
    rate: f64,
    mix: f64,
    held: Option<[f32; 2]>,
    bounds: Option<super::LoopRegion>,
}

impl Fade {
    fn seam(input: [f32; 2]) -> Self {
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
        head.bounds = deck.region.filter(|r| deck.position >= r.start);
        head
    }

    fn sample(&self, samples: &[[f32; 2]]) -> [f32; 2] {
        if let Some(held) = self.held {
            return held;
        }
        if let Some(region) = self.bounds {
            let len = region.end.ceil() as usize;
            let at = self.position.max(region.start).min((len - 1) as f64);
            return read(&samples[..len], at);
        }
        read(samples, self.position.max(0.))
    }

    fn new(position: f64, rate: f64) -> Self {
        Self {
            position,
            rate,
            mix: 0.,
            held: None,
            bounds: None,
        }
    }
}

pub(super) fn read(samples: &[[f32; 2]], pos: f64) -> [f32; 2] {
    let i = pos as usize;
    let Some(a) = samples.get(i) else {
        return [0.; 2];
    };
    let b = samples.get(i + 1).unwrap_or(a);
    let frac = (pos - i as f64) as f32;
    std::array::from_fn(|ch| {
        let sample = a[ch] + (b[ch] - a[ch]) * frac;
        if sample.is_finite() {
            sample.clamp(-16., 16.)
        } else {
            0.
        }
    })
}

impl Engine {
    pub fn render(&mut self, output: &mut [[f32; 2]], sample_rate: u32) {
        output.fill([0.; 2]);
        self.peaks.fill(0.);
        self.master_peak = 0.;
        if sample_rate == 0 || output.is_empty() {
            return;
        }
        let poles =
            [250., 4000.].map(|hz| 1. - (-std::f32::consts::TAU * hz / sample_rate as f32).exp());
        let sides = self.crossfader_levels();
        let mut elapsed = [0.; 256];
        self.transport_changed();
        for chunk in output.chunks_mut(elapsed.len()) {
            let count = self.beat_clock(&mut elapsed[..chunk.len()], sample_rate);
            for (index, deck) in self.decks.iter_mut().enumerate() {
                if !deck.playing {
                    continue;
                }
                deck.prepare_mixer(index, sides, level(self.master), sample_rate);
                let linked = deck.synced || self.master_deck == Some(index);
                deck.mix(
                    chunk,
                    if linked { &elapsed[..count] } else { &[] },
                    sample_rate,
                    poles,
                    &mut self.peaks[index],
                );
            }
            self.transport_changed();
        }
        for sample in output.iter_mut().flatten() {
            if sample.is_finite() {
                self.master_peak = self.master_peak.max(sample.abs());
                *sample = sample.clamp(-1., 1.);
            } else {
                *sample = 0.;
            }
        }
    }

    // Measure the master's beat progress once, before any deck advances. A/B/C/D
    // rendering order and different source sample rates cannot shift this clock.
    fn beat_clock(&self, elapsed: &mut [f64], sample_rate: u32) -> usize {
        let Some(index) = self.master_deck else {
            return 0;
        };
        if !self
            .decks
            .iter()
            .any(|d| d.synced && d.playing && !d.audition)
        {
            return 0;
        }
        let master = &self.decks[index];
        let (Some(grid), Some(track)) = (&master.grid, &master.track) else {
            return 0;
        };
        let region = master.render_region(true);
        let mut pos = master.position;
        let step = master.rate * track.rate as f64 / sample_rate as f64;
        let mut previous = grid.beat_at(pos);
        let mut total = 0.;
        for (i, beat) in elapsed.iter_mut().enumerate() {
            if pos >= track.samples.len() as f64 {
                return i;
            }
            // A momentary jog moves only the deck being nudged.
            let end = pos + step;
            let (next, wrapped) = match region {
                Some(r) if end >= r.end => (grid.beat_at(r.wrap(end)), r.beats.unwrap_or_default()),
                _ => (grid.beat_at(end), 0.),
            };
            total += next + wrapped - previous;
            *beat = total;
            pos += step * (1. + master.bend);
            if let Some(region) = region {
                pos = region.wrap(pos);
            }
            previous = if master.bend == 0. {
                next
            } else {
                grid.beat_at(pos)
            };
        }
        elapsed.len()
    }
}

impl Deck {
    fn mix(
        &mut self,
        output: &mut [[f32; 2]],
        beats: &[f64],
        sample_rate: u32,
        poles: [f32; 2],
        peak: &mut f32,
    ) {
        let Some(track) = &self.track else {
            self.pause();
            return;
        };
        if track.rate == 0 || !self.rate.is_finite() || self.rate <= 0. {
            self.pause();
            return;
        }
        let scale = track.rate as f64 / sample_rate as f64;
        let bend = 1. + self.bend;
        let len = track.samples.len() as f64;
        let region = self.render_region(!beats.is_empty());
        if let Some(active) = self.region {
            self.position = if self.reverse {
                active.wrap_back(self.position)
            } else {
                active.wrap(self.position)
            };
        }
        let samples = match region {
            Some(r) => &track.samples[..r.end.ceil() as usize],
            None => &track.samples[..],
        };
        let mut follower = self
            .grid
            .as_ref()
            .filter(|_| self.synced && !self.audition)
            .map(|grid| (grid, grid.beat_at(self.position)));
        for (i, frame) in output.iter_mut().enumerate() {
            if !super::reverse::available(self.reverse, self.position, len) {
                break;
            }
            let at = if self.reverse {
                (self.position - 1.).max(region.map_or(0., |r| r.start))
            } else {
                self.position
            };
            let mut input = read(samples, at);
            if let Some(fade) = &mut self.fade {
                let old = fade.sample(&track.samples);
                input = std::array::from_fn(|ch| old[ch] + (input[ch] - old[ch]) * fade.mix as f32);
                fade.position += fade.rate * scale;
                let hz = if fade.held.is_some() { 1000. } else { 200. };
                fade.mix += hz / sample_rate as f64;
                if fade.mix >= 1. {
                    self.fade = None;
                }
            }
            let audible =
                self.roll
                    .sample(input, &track.samples, self.grid.as_deref(), sample_rate);
            let step = self.rate * bend * track.rate as f64 / sample_rate as f64;
            let audible = self
                .overlay
                .sample(audible, &track.samples, step, sample_rate);
            self.mixer.mix(audible, frame, poles, peak);
            let mut next = if self.reverse {
                let pos = self.position - step;
                region.map_or(pos, |r| r.wrap_back(pos))
            } else {
                let pos = self.position + step;
                region.map_or(pos, |r| r.wrap(pos))
            };
            if let (Some((grid, start)), Some(elapsed)) = (&mut follower, beats.get(i)) {
                let mut target = grid.frame_at(*start + elapsed * bend);
                let mut distance = target - self.position;
                if let Some(region) = region.filter(|r| target >= r.end)
                    && let Some(beats) = region.beats
                {
                    // Carry fractional beat overshoot into the first grid segment.
                    *start -= beats;
                    target = grid.frame_at(*start + elapsed * bend).max(region.start);
                    distance = (region.end - self.position) + (target - region.start);
                }
                let rate = distance / (scale * bend);
                // Allow round-off when differencing absolute source frame numbers.
                if let Some(rate) = super::sync::bounded_rate(rate) {
                    self.rate = rate;
                    next = target;
                } else {
                    self.synced = false;
                    self.armed = false;
                    self.sync_loss = Some(super::sync::RANGE_ERROR);
                    follower = None;
                }
            }
            if region.is_some()
                && (if self.reverse {
                    next > self.position
                } else {
                    next < self.position
                })
            {
                // One millisecond from the last rendered stereo frame. Do not
                // play beyond OUT or consume any extra frames from the loop.
                self.fade = Some(Fade::seam(input));
            }
            if let Some(grid) = self.grid.as_deref() {
                self.roll.advance(grid, self.position, next, region);
            }
            self.position = next;
        }
        if !super::reverse::available(self.reverse, self.position, len) {
            if self.audition {
                self.cue_up();
            } else {
                if self.repeat && !beats.is_empty() && region.is_none() {
                    self.sync_loss = Some("Too short to repeat in Sync.");
                }
                self.position = if self.reverse { 0. } else { len };
                self.pause();
            }
        }
    }
}
