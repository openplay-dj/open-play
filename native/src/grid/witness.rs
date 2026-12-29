//! Independent, grid-blind timing evidence for the offline drift check.
use std::f32::consts::TAU;

const RISE: usize = 5;
const PRIOR: usize = 25;

/// Source frames at the leading edges of strong attacks. The same events
/// must be used for both grids, even if a proposed correction shifts a beat.
pub(crate) fn attacks(samples: &[[f32; 2]], rate: u32) -> Vec<f64> {
    if !(8000..=384000).contains(&rate) {
        return Vec::new();
    }
    let hop = (rate as f64 / 1000.).round() as usize;
    let spacing = (rate as usize * 80).div_ceil(1000);
    let hp = (-TAU * 35. / rate as f32).exp();
    let lp = 1. - (-TAU * 250. / rate as f32).exp();
    let mut dc = [0.; 2];
    let mut bass = [0.; 2];
    let mut history = [0_f32; PRIOR + RISE];
    let mut events = Vec::new();
    let mut strength = 0.;
    let mut last = 0;

    for (i, chunk) in samples.chunks(hop).enumerate() {
        let mut energy = 0.;
        for frame in chunk {
            for c in 0..2 {
                let x = frame[c] - dc[c];
                dc[c] += (1. - hp) * x;
                bass[c] += lp * (x - bass[c]);
                // A small broadband contribution retains very short clicks.
                energy += bass[c] * bass[c] + 0.04 * x * x;
            }
        }
        if !energy.is_finite() {
            return Vec::new();
        }
        history.rotate_left(1);
        history[PRIOR + RISE - 1] = energy / hop as f32;
        let (prior, rise) = history.split_at(PRIOR);
        let floor = prior.iter().sum::<f32>() / PRIOR as f32;
        let power = rise.iter().sum::<f32>() / RISE as f32;
        if power < 1e-10 || power <= 3. * floor {
            continue;
        }
        // Backdate the five-cell window to the first strong rise, not the
        // peak of the kick. Ignore its later lobes and weaker nearby hits.
        let threshold = floor + 0.25 * (power - floor);
        let Some(first) = rise.iter().position(|&x| x >= threshold) else {
            continue;
        };
        let start = (i + 1 + first).saturating_sub(RISE) * hop;
        let score = power - floor;
        if !events.is_empty() && start < last + spacing {
            if start < last || score <= strength {
                continue;
            }
            events.pop();
        }
        last = start;
        strength = score;
        events.push(start as f64);
    }
    events
}

#[test]
fn witness_keeps_opposite_polarity_clicks_and_rejects_weaker_lobes() {
    let mut pcm = vec![[0.; 2]; 8000];
    assert!(attacks(&pcm, 8000).is_empty());
    for at in [137, 4137] {
        pcm[at] = [1., -1.];
        pcm[at + 160] = [0.2, -0.2];
    }
    let hits = attacks(&pcm, 8000);
    assert_eq!(hits.len(), 2);
    for (actual, expected) in hits.iter().zip([137., 4137.]) {
        assert!((actual - expected).abs() <= 8.);
    }
}
