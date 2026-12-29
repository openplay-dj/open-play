use std::f32::consts::TAU;

// Preserve transients with opposite stereo polarities. Blend in full-band attacks
// so bright clicks still register when the bass filter sees very little energy.
pub(super) fn envelope(
    samples: &[[f32; 2]],
    rate: u32,
    hop: usize,
) -> Option<(Vec<f64>, Vec<f64>)> {
    let alpha = 1. - (-TAU * 220. / rate as f32).exp();
    let mut low = [0_f32; 2];
    let mut previous = [0.; 2];
    let mut attacks = Vec::with_capacity(samples.len() / hop);
    let mut broadband = Vec::with_capacity(samples.len() / hop);
    let (mut energy, mut sum, mut squares) = (0., 0., 0.);
    for (i, chunk) in samples.chunks_exact(hop).enumerate() {
        let mut power = [0.; 2];
        for frame in chunk {
            for c in 0..2 {
                let x = frame[c];
                low[c] += alpha * (x - low[c]);
                power[0] += low[c] * low[c];
                power[1] += (x - low[c]) * (x - low[c]);
            }
        }
        if !power.iter().all(|v| v.is_finite()) {
            return None;
        }
        energy += (power[0] + power[1]) as f64;
        if i % 20 == 19 {
            sum += energy;
            squares += energy * energy;
            energy = 0.;
        }
        let rms = power.map(|v| (v / hop as f32).sqrt() as f64);
        let bass = (rms[0] - previous[0]).max(0.);
        let bright = (rms[1] - previous[1]).max(0.);
        attacks.push(bass + bright * 0.15);
        broadband.push(bright + bass * 0.15);
        previous = [rms[0], 0.65 * previous[1] + 0.35 * rms[1]];
    }
    // Short hops can alias steady bass oscillations into a plausible pulse.
    // Require at least 5% energy variation across longer (~100 ms) blocks.
    let blocks = (attacks.len() / 20) as f64;
    if squares * blocks <= sum * sum * (1. + 0.05 * 0.05) {
        return None;
    }
    Some((attacks, broadband))
}

// Pick a recurring pulse across the entire recording. Smooth only the
// autocorrelation input so the phase fit retains the original attack times.
pub(super) fn period(flux: &[f64], hz: f64, range: super::BpmRange) -> Option<(f64, f64)> {
    let mean = flux.iter().sum::<f64>() / flux.len() as f64;
    let centered: Vec<_> = flux
        .windows(5)
        .map(|w| w.iter().sum::<f64>() - 5. * mean)
        .collect();
    let energy = centered.iter().map(|x| x * x).sum::<f64>();
    if energy < 1e-9 {
        return None;
    }
    let lo = (60. * hz / f64::from(range.max)).floor() as usize;
    let hi = (60. * hz / f64::from(range.min)).ceil() as usize;
    let correlate = |lag: usize| {
        centered
            .iter()
            .zip(&centered[lag..])
            .map(|(a, b)| a * b)
            .sum::<f64>()
            / energy
    };
    let correlations: Vec<_> = (lo - 1..=hi + 1).map(correlate).collect();
    // Rounded lag endpoints can include a stronger octave just outside
    // the requested range. Exclude it before ranking supported peaks.
    let peaks = correlations.windows(3).enumerate().filter_map(|(i, w)| {
        let [a, b, c] = [w[0], w[1], w[2]];
        if b <= a || b < c {
            return None;
        }
        let delta = 0.5 * (a - c) / (a - 2. * b + c);
        let period = (lo + i) as f64 + delta;
        let tolerance = 0.5;
        (range == super::BpmRange::default()
            || (period + tolerance >= 60. * hz / f64::from(range.max)
                && period - tolerance <= 60. * hz / f64::from(range.min)))
        .then_some((period, b))
    });
    let best = peaks.clone().map(|(_, b)| b).fold(0., f64::max);
    if best < 0.11 {
        return None;
    }
    for (mut period, b) in peaks {
        if b >= best * 0.9 {
            // A longer baseline resolves sub-hop differences in the estimated tempo.
            for multiple in [8., 32.] {
                let lag = (period * multiple).round() as usize;
                if lag * 3 > centered.len() {
                    break;
                }
                let (index, score) = (lag - 8..=lag + 8)
                    .map(|j| (j, correlate(j)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))?;
                if score < b * 0.5 || index.abs_diff(lag) == 8 {
                    break;
                }
                let a = correlate(index - 1);
                let c = correlate(index + 1);
                let delta = 0.5 * (a - c) / (a - 2. * score + c);
                if delta.is_finite() {
                    period = (index as f64 + delta) / multiple;
                }
            }
            return Some((period, b));
        }
    }
    None
}

// Search for a supported local phase and slope, then refine with distinct beats.
pub(super) fn fit(section: &[f64], period: f64) -> Option<(f64, f64)> {
    let count = section.len() as f64 / period;
    if count < 6. {
        return None;
    }
    let peak = section.iter().copied().fold(0., f64::max);
    let threshold = (peak * 0.12).max(1.5 * section.iter().sum::<f64>() / section.len() as f64);
    let mut peaks: Vec<(f64, f64)> = vec![];
    for (i, &value) in section.iter().enumerate() {
        if value <= threshold {
            continue;
        }
        if let Some(last) = peaks.last_mut()
            && i as f64 - last.0 < period * 0.16
        {
            if value > last.1 {
                *last = (i as f64, value);
            }
        } else {
            peaks.push((i as f64, value));
        }
    }
    let mut best = (0., 0., period);
    for step in -10..=10 {
        let p = period * (1. + 0.002 * step as f64);
        for bin in 0..64 {
            let phase = p * bin as f64 / 64.;
            let score = peaks
                .iter()
                .map(|&(t, w)| {
                    let beat = (t - phase) / p;
                    w * (1. - (beat - beat.round()).abs() * 10.).max(0.)
                })
                .sum::<f64>();
            if score > best.0 {
                best = (score, phase, p);
            }
        }
    }
    let (_, mut phase, mut p) = best;
    for _ in 0..2 {
        let (mut n, mut x, mut y, mut xx, mut xy) = (0., 0., 0., 0., 0.);
        for &(t, _) in &peaks {
            let beat = ((t - phase) / p).round();
            if (t - phase - beat * p).abs() > p * 0.07 {
                continue;
            }
            n += 1.;
            x += beat;
            y += t;
            xx += beat * beat;
            xy += beat * t;
        }
        if n < (count * 0.5).max(5.) {
            return None;
        }
        p = (n * xy - x * y) / (n * xx - x * x);
        phase = (y - p * x) / n;
    }
    if !(0.975..=1.025).contains(&(p / period)) {
        return None;
    }
    let center = phase + ((section.len() as f64 * 0.5 - phase) / p).round() * p;
    Some((center, p))
}
