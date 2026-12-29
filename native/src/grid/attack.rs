//! Phase clock ported from prototype/analysis.js. Keep the native broadband
//! tempo estimate and local tempo sections, but time beats from bass attacks.
use std::f64::consts::TAU;

pub(super) fn envelope(samples: &[[f32; 2]], rate: u32) -> (Vec<f64>, usize) {
    const BLOCK: usize = 128;
    let factor = (rate as usize / 11025).max(1);
    let hz = rate as f64 / factor as f64;
    let hp = (-TAU * 35. / hz).exp();
    let lp = 1. - (-TAU * 250. / hz).exp();
    // Select a channel before summing samples so inverted stereo survives.
    let mut energy = [0_f64; 2];
    for frame in samples {
        for c in 0..2 {
            energy[c] += f64::from(frame[c]).powi(2);
        }
    }
    let ch = usize::from(energy[1] > energy[0]);
    let (mut prev, mut high, mut low, mut last) = (0., 0., 0., 0.);
    let hop = BLOCK * factor;
    let attacks = samples
        .chunks(hop)
        .map(|block| {
            let mut power = 0.;
            for chunk in block.chunks_exact(factor) {
                let x = chunk.iter().map(|f| f64::from(f[ch])).sum::<f64>() / factor as f64;
                high = hp * (high + x - prev);
                prev = x;
                low += lp * (high - low);
                power += low * low;
            }
            let rms = (power / BLOCK as f64).sqrt();
            let rise = (rms - last).max(0.);
            last = rms;
            rise
        })
        .collect();
    (attacks, hop)
}

// Anchor the refractory interval to the first qualifying local peak.
// A louder tail must not drag the attack forward and extend that interval.
pub(super) fn select(flux: &mut [f64], hz: f64, period: f64) {
    let peak = flux.iter().copied().fold(0., f64::max);
    let threshold = (peak * 0.12).max(1.5 * flux.iter().sum::<f64>() / flux.len() as f64);
    let mut prior = 0.;
    let mut next = 0.;
    let spacing = (hz * 0.12).min(period * 0.25);
    for i in 0..flux.len() {
        let x = flux[i];
        if i as f64 >= next
            && x > threshold
            && x >= prior
            && x > flux.get(i + 1).copied().unwrap_or_default()
        {
            next = i as f64 + spacing;
        } else {
            flux[i] = 0.;
        }
        prior = x;
    }
}

// Once a section has picked a beat, refine its center against 5 ms
// transients. Fitting on the fine bins directly lets a nearby subdivision
// win the whole section. Use a single median offset to preserve the slope.
pub(super) fn refine(
    section: &[f64],
    start: usize,
    center: f64,
    period: f64,
    block: usize,
    fine: &[f64],
    hop: usize,
) -> f64 {
    let mut offsets = vec![];
    for (i, &strength) in section.iter().enumerate() {
        let beat = (i as f64 - center) / period;
        if strength <= 0. || (beat - beat.round()).abs() > 0.07 {
            continue;
        }
        let frame = (start + i) * block;
        let left = (frame / hop).saturating_sub(1);
        let right = (frame + block).div_ceil(hop).min(fine.len());
        if let Some(at) = (left..right).max_by(|&a, &b| fine[a].total_cmp(&fine[b])) {
            offsets.push((at * hop) as f64 - frame as f64);
        }
    }
    if offsets.len() < 5 {
        0.
    } else {
        super::drift::percentile(offsets, 0.5)
    }
}

#[test]
fn attack_timing_resists_louder_tails_and_keeps_sixteenths() {
    let mut peaks = vec![0.; 960];
    peaks[3] = 0.9;
    for k in (34..960).step_by(96) {
        peaks[k] = 0.6;
        peaks[k + 12] = 0.9;
        peaks[k + 22] = 1.;
        peaks[k + 24] = 0.4;
    }
    select(&mut peaks, 200., 96.);
    for k in (34..960).step_by(96) {
        assert_eq!(
            [peaks[k], peaks[k + 12], peaks[k + 22], peaks[k + 24]],
            [0.6, 0., 0., 0.4]
        );
    }
    let (center, period) = super::pulse::fit(&peaks, 96.).unwrap();
    assert!((period - 96.).abs() < 0.01 && (center - 34.).rem_euclid(period) < 0.01);
}
