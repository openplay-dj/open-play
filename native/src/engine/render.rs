use super::{Deck, Engine, Fade, level, pitch};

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
        self.render_with_cue(output, &mut [], sample_rate);
    }

    pub fn render_with_cue(
        &mut self,
        output: &mut [[f32; 2]],
        headphones: &mut [[f32; 2]],
        sample_rate: u32,
    ) {
        output.fill([0.; 2]);
        headphones.fill([0.; 2]);
        self.peaks.fill(0.);
        self.master_peak = 0.;
        if sample_rate == 0 || output.is_empty() {
            return;
        }
        let poles =
            [250., 4000.].map(|hz| 1. - (-std::f32::consts::TAU * hz / sample_rate as f32).exp());
        self.prepare_monitor(sample_rate);
        let sides = self.crossfader_levels();
        let mut elapsed = [0.; 256];
        self.transport_changed();
        let pre_master = self.recording.as_ref().is_some_and(|tap| tap.pre_master());
        let mut pre = [[0.; 2]; 256];
        let mut start = 0;
        while start < output.len() {
            let size = self.bend_block_size(elapsed.len().min(output.len() - start), sample_rate);
            let end = start + size;
            let chunk = &mut output[start..end];
            let phones_end = end.min(headphones.len());
            let phones = headphones.get_mut(start..phones_end).unwrap_or_default();
            start = end;
            let mix = if pre_master {
                pre[..chunk.len()].fill([0.; 2]);
                &mut pre[..chunk.len()]
            } else {
                &mut pre[..0]
            };
            let count = self.beat_clock(&mut elapsed[..chunk.len()], sample_rate);
            for (index, deck) in self.decks.iter_mut().enumerate() {
                if !deck.playing && !deck.scratch_only() {
                    continue;
                }
                deck.prepare_mixer(index, self.mixer, sides, level(self.master), sample_rate);
                let linked = deck.synced || self.master_deck == Some(index);
                deck.mix(
                    Buses {
                        output: chunk,
                        phones,
                        mix,
                    },
                    if linked { &elapsed[..count] } else { &[] },
                    sample_rate,
                    poles,
                    &mut self.peaks[index],
                );
            }
            if pre_master && let Some(tap) = &mut self.recording {
                tap.capture(mix, sample_rate);
            }
            self.advance_bends(size, sample_rate);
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
        if !pre_master && let Some(tap) = &mut self.recording {
            tap.capture(output, sample_rate);
        }
        self.monitor.finish(output, headphones);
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

struct Buses<'a> {
    output: &'a mut [[f32; 2]],
    phones: &'a mut [[f32; 2]],
    mix: &'a mut [[f32; 2]],
}

impl Deck {
    fn mix(
        &mut self,
        buses: Buses<'_>,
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
        if self.scratch_only() {
            for (i, frame) in buses.output.iter_mut().enumerate() {
                if !self.scratch_only() {
                    break;
                }
                let audible = self
                    .scratch
                    .sample([0.; 2], &track.samples, scale, sample_rate);
                self.mixer.mix(
                    audible,
                    frame,
                    buses.phones.get_mut(i),
                    buses.mix.get_mut(i),
                    poles,
                    peak,
                );
            }
            return;
        }
        let pitch = pitch::Settings::new(self, sample_rate, scale);
        let bend = 1. + self.bend;
        let len = track.samples.len() as f64;
        let start = self.position;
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
        for (i, frame) in buses.output.iter_mut().enumerate() {
            if !super::reverse::available(self.reverse, self.position, len) {
                break;
            }
            let at = if self.reverse {
                (self.position - 1.).max(region.map_or(0., |r| r.start))
            } else {
                self.position
            };
            let step = self.rate * bend * track.rate as f64 / sample_rate as f64;
            let speed = if self.reverse { -step } else { step };
            let lower = region
                .filter(|r| self.position >= r.start)
                .map_or(0., |r| r.start);
            let mut input = self.reader.sample(samples, at, lower, speed, pitch);
            if let Some(fade) = &mut self.fade
                && fade.apply(&mut input, &track.samples, scale, sample_rate)
            {
                self.fade = None;
            }
            let audible =
                self.roll
                    .sample(input, &track.samples, self.grid.as_deref(), step, pitch);
            let audible = self.overlay.sample(audible, &track.samples, step, pitch);
            let audible = self
                .scratch
                .sample(audible, &track.samples, scale, sample_rate);
            self.mixer.mix(
                audible,
                frame,
                buses.phones.get_mut(i),
                buses.mix.get_mut(i),
                poles,
                peak,
            );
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
                self.reader = Default::default();
                self.fade = Some(Fade::seam(input));
            }
            if let Some(grid) = self.grid.as_deref() {
                self.roll.advance(grid, self.position, next, region);
            }
            self.position = next;
        }
        if !super::reverse::available(self.reverse, self.position, len) {
            self.finish_boundary(start, len, !beats.is_empty() && region.is_none());
        }
    }
}
