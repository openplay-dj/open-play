// Align a new grain to the outgoing one, using a shared stereo offset.
// Comparing the two channels individually also works for anti-phase material.
const PROBES: usize = 40;

pub(super) fn choose(
    samples: &[[f32; 2]],
    old: f64,
    desired: f64,
    step: f64,
    cfg: super::Settings,
) -> f64 {
    let limit = (samples.len() - 1) as f64;
    let stride = step * cfg.rate as f64 * 0.004 / PROBES as f64;
    let span = stride * (PROBES - 1) as f64;
    let low = (-span).max(0.);
    let high = limit - span.max(0.);
    if high <= low || old < low || old > high {
        return desired.clamp(0., limit);
    }
    let center = desired.clamp(low, high);
    // At -24 semitones, a 6 ms output window spans only 1.5 ms of
    // source material. Keep enough source history to find the next cycle.
    let radius = (step.abs().max(cfg.scale) * cfg.rate as f64 * 0.006).clamp(16., 1000.);
    let left = (center - radius).max(low).ceil();
    let right = (center + radius).min(high).floor();
    if left >= right {
        return center;
    }
    let mut prior = [[0f32; 2]; PROBES];
    let mut energy = 0.;
    for (i, pair) in prior.iter_mut().enumerate() {
        *pair = super::super::render::read(samples, old + stride * i as f64);
        energy += pair[0] * pair[0] + pair[1] * pair[1];
    }
    if energy < 1e-9 {
        return center;
    }
    let offsets: [isize; PROBES] = std::array::from_fn(|i| (stride * i as f64).round() as isize);
    let score = |at: f64| {
        let mut product = 0.;
        let mut power = energy;
        for (&delta, pair) in offsets.iter().zip(&prior) {
            let x = samples[(at as isize + delta) as usize];
            product += x[0] * pair[0] + x[1] * pair[1];
            power += x[0] * x[0] + x[1] * x[1];
        }
        let error = ((at - center) / radius) as f32;
        2. * product / power - 0.035 * error * error
    };
    let coarse = ((right - left) / 96.).ceil().max(1.);
    let mut best = center.round().clamp(left, right);
    let mut quality = score(best);
    let mut at = left;
    while at <= right {
        let merit = score(at);
        if merit > quality {
            best = at;
            quality = merit;
        }
        at += coarse;
    }
    let end = (best + coarse).min(right);
    at = (best - coarse).max(left);
    while at <= end {
        let merit = score(at);
        if merit > quality {
            best = at;
            quality = merit;
        }
        at += 1.;
    }
    if best > left && best < right {
        let (a, b) = (score(best - 1.), score(best + 1.));
        let curvature = 2. * quality - a - b;
        if curvature > 1e-7 {
            best += f64::from((0.5 * (b - a) / curvature).clamp(-0.5, 0.5));
        }
    }
    best
}
