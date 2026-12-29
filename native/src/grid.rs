//! Beat coordinates are fractional and remain in decoded source frames at every playback rate.
mod attack;
pub(crate) mod drift;
mod proposal;
mod range;
pub use range::BpmRange;
#[path = "grid/pulse.rs"]
mod pulse;
#[cfg(test)]
#[path = "grid/tests.rs"]
mod tests;
mod witness;

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Legacy,
    BassAttack,
}

#[derive(Clone, Debug)]
struct Anchor {
    beat: f64,
    frame: f64,
    period: f64,
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub bpm: f64,
    /// Relative pulse support, not a probability or a verified downbeat.
    pub confidence: f64,
    rate: u32,
    anchors: Vec<Anchor>,
    manual: usize,
}

fn bounded(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(-1e12, 1e12)
    } else {
        0.
    }
}

impl Grid {
    pub fn fixed(bpm: f64, anchor_frame: f64, rate: u32) -> Option<Self> {
        if !(1.0..=999.).contains(&bpm) || rate == 0 || anchor_frame != bounded(anchor_frame) {
            return None;
        }
        Some(Self {
            bpm,
            confidence: 1.,
            rate,
            manual: 0,
            anchors: vec![Anchor {
                beat: 0.,
                frame: anchor_frame,
                period: 60. * rate as f64 / bpm,
            }],
        })
    }

    pub(crate) fn scaled_pulse(&self, factor: f64) -> Option<Self> {
        let mut next = self.clone();
        next.bpm *= factor;
        if !(30.0..=300.).contains(&next.bpm) {
            return None;
        }
        for a in &mut next.anchors {
            a.beat *= factor;
            a.period /= factor;
        }
        Some(next)
    }

    pub fn shifted(&self, delta_frames: f64) -> Self {
        let mut next = self.clone();
        let delta = bounded(delta_frames);
        for a in &mut next.anchors {
            a.frame += delta;
        }
        next
    }

    /// Replace the analyzed tail with source-time tempo sections. Keep beat
    /// coordinates continuous, including fractional beats at subsequent edits.
    pub fn warped(&self, markers: impl IntoIterator<Item = (f64, f64)>) -> Option<Self> {
        let mut grid = self.clone();
        for (frame, bpm) in markers {
            if frame != bounded(frame) || frame < 0. || !(30.0..=300.).contains(&bpm) {
                return None;
            }
            if grid.manual == 0 {
                let keep = grid.anchors.partition_point(|a| a.frame < frame);
                if keep == 0 {
                    let period = grid.anchors[0].period;
                    let beat = grid.beat_at(frame);
                    grid.anchors[0] = Anchor {
                        beat: beat - 1.,
                        frame: frame - period,
                        period,
                    };
                }
                grid.anchors.truncate(keep.max(1));
            } else if frame - grid.anchors.last()?.frame < 0.01 * self.rate as f64 {
                return None;
            }
            let beat = grid.beat_at(frame);
            grid.anchors.push(Anchor {
                beat,
                frame,
                period: 60. * self.rate as f64 / bpm,
            });
            grid.manual += 1;
        }
        Some(grid)
    }

    /// Export a fresh analysis as an editable draft. A multiple of four
    /// keeps the original bar accents even when beat zero precedes the audio.
    pub fn draft_sections(&self) -> Vec<(f64, f64)> {
        let start = 4. * (self.beat_at(0.) / 4.).ceil();
        let rate = self.rate as f64;
        let first = (
            self.frame_at(start).max(0.) / rate,
            60. * rate / self.anchors[0].period,
        );
        std::iter::once(first)
            .chain(
                self.anchors
                    .windows(2)
                    .filter(|pair| pair[0].period != pair[1].period)
                    .map(|pair| (pair[1].frame / rate, 60. * rate / pair[1].period)),
            )
            .collect()
    }

    pub fn marker_frames(&self) -> impl Iterator<Item = f64> + '_ {
        self.anchors[self.anchors.len() - self.manual..]
            .iter()
            .map(|a| a.frame)
    }

    // First and last fitted slopes also extrapolate into intros, tails and pre-roll.
    fn segment(&self, before: impl Fn(&Anchor) -> bool) -> &Anchor {
        &self.anchors[self.anchors.partition_point(before).saturating_sub(1)]
    }

    pub fn beat_at(&self, frame: f64) -> f64 {
        let frame = bounded(frame);
        let a = self.segment(|a| a.frame <= frame);
        a.beat + (frame - a.frame) / a.period
    }

    pub fn frame_at(&self, beat: f64) -> f64 {
        let beat = bounded(beat);
        let a = self.segment(|a| a.beat <= beat);
        a.frame + (beat - a.beat) * a.period
    }

    pub fn local_bpm(&self, frame: f64) -> f64 {
        let frame = bounded(frame);
        60. * self.rate as f64 / self.segment(|a| a.frame <= frame).period
    }
}

#[cfg(test)]
pub fn analyze(samples: &[[f32; 2]], rate: u32) -> Option<Grid> {
    analyze_with(samples, rate, Phase::BassAttack)
}

/// Fit the entire track off the audio thread. Unreliable regions add no timing anchors.
pub fn analyze_with(samples: &[[f32; 2]], rate: u32, detector: Phase) -> Option<Grid> {
    estimate(samples, rate, detector, BpmRange::default())
}

fn estimate(samples: &[[f32; 2]], rate: u32, detector: Phase, range: BpmRange) -> Option<Grid> {
    if !(8000..=384000).contains(&rate) || samples.len() < 6 * rate as usize {
        return None;
    }
    let hop = (rate as f64 / 200.).round() as usize;
    let hz = rate as f64 / hop as f64;
    let (flux, broadband) = pulse::envelope(samples, rate, hop)?;
    let candidates = pulse::periods(&broadband, hz, range)?;
    let attacks = (detector == Phase::BassAttack).then(|| attack::envelope(samples, rate));
    candidates.into_iter().find_map(|(period, confidence)| {
        fit_grid(rate, hop, &flux, attacks.as_ref(), period, confidence)
            .filter(|grid| range.contains(grid.bpm))
    })
}

fn fit_grid(
    rate: u32,
    hop: usize,
    flux: &[f64],
    attacks: Option<&(Vec<f64>, usize)>,
    period: f64,
    confidence: f64,
) -> Option<Grid> {
    let (events, block, period) = match attacks {
        None => (None, hop, period),
        Some((source, block)) => {
            let block = *block;
            let mut attacks = source.clone();
            let scaled = period * hop as f64 / block as f64;
            attack::select(&mut attacks, rate as f64 / block as f64, scaled);
            (Some(attacks), block, scaled)
        }
    };
    let phase_flux = events.as_deref().unwrap_or(flux);
    let width = (24. * period).round() as usize;
    let mut fits = vec![];
    for (i, section) in phase_flux.chunks(width).enumerate() {
        let Some((center, local)) = pulse::fit(section, period) else {
            continue;
        };
        let start = i * width;
        let mut frame = (center + start as f64) * block as f64;
        if events.is_some() {
            frame += attack::refine(section, start, center, local, block, flux, hop);
        }
        let local = local * block as f64;
        fits.push((frame, local));
    }
    if fits.is_empty()
        || (confidence < 0.28 && fits.len() < phase_flux.len().div_ceil(width).div_ceil(2))
    {
        return None;
    }
    let typical = period * block as f64;
    // Select an attack supported by other sections. Intros sometimes emphasize
    // a different subdivision from the body of the recording.
    let mut votes = [0.; 64];
    for &(frame, _) in &fits {
        for (bin, value) in votes.iter_mut().enumerate() {
            let x = frame / typical - bin as f64 / 64.;
            *value += (1. - (x - x.round()).abs() * 8.).max(0.);
        }
    }
    let phase = votes
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?
        .0 as f64
        / 64.;
    let mut anchors: Vec<Anchor> = vec![];
    for &(frame, local) in &fits {
        let beat = if let Some(prev) = anchors.last_mut() {
            let distance = frame - prev.frame;
            // Near a real tempo change both neighboring slopes matter. Across
            // a break, use the track pulse so a noisy slope cannot add a beat.
            let elapsed = distance / typical;
            let beats = elapsed.round();
            let local_elapsed = 2. * distance / (prev.period + local);
            let supported =
                distance < 36. * typical && (local_elapsed - local_elapsed.round()).abs() < 0.12;
            let beats = if supported {
                local_elapsed.round()
            } else if (elapsed - beats).abs() < 0.09 {
                beats
            } else {
                continue;
            };
            prev.period = distance / beats;
            prev.beat + beats
        } else {
            let residual = frame / typical - phase;
            if (residual - residual.round()).abs() > 0.12 {
                continue;
            }
            (frame / typical).floor()
        };
        anchors.push(Anchor {
            beat,
            frame,
            period: local,
        });
    }
    if anchors.len() > 1 {
        let last = anchors.len() - 1;
        anchors[last].period = anchors[last - 1].period;
    }
    let first = anchors.first()?;
    let last = anchors.last()?;
    let average = if anchors.len() == 1 {
        first.period
    } else {
        (last.frame - first.frame) / (last.beat - first.beat)
    };
    Some(Grid {
        bpm: 60. * rate as f64 / average,
        confidence,
        rate,
        anchors,
        manual: 0,
    })
}
