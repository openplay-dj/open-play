//! Candidate tempo sections from short-hop flux. The independent attack
//! check in drift.rs must still approve the resulting map on the original PCM.
use super::{Grid, drift::percentile, pulse};

#[derive(Clone, Copy)]
struct Point {
    beat: f64,
    time: f64,
}

fn simplify(points: &[Point], keep: &mut Vec<Point>) -> Option<()> {
    if keep.len() >= 64 {
        return None;
    }
    let a = points[0];
    let b = *points.last()?;
    let mut split = 0;
    let mut worst = 0.005;
    for (i, p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let predicted = a.time + (b.time - a.time) * (p.beat - a.beat) / (b.beat - a.beat);
        let error = (predicted - p.time).abs();
        if error > worst {
            worst = error;
            split = i;
        }
    }
    if split == 0 {
        keep.push(b);
    } else {
        simplify(&points[..=split], keep)?;
        simplify(&points[split..], keep)?;
    }
    Some(())
}

// Return beat zero and a small set of (start second, BPM) segments.
// The initial anchor stays on the same beat and keeps the DJ's early phase.
pub(super) fn fit(samples: &[[f32; 2]], current: &Grid) -> Option<(f64, Vec<(f64, f64)>)> {
    let rate = current.rate as f64;
    let hop = (rate / 200.).round() as usize;
    let (flux, _) = pulse::envelope(samples, current.rate, hop)?;
    let threshold = (flux.iter().copied().fold(0., f64::max) * 0.08)
        .max(1.5 * flux.iter().sum::<f64>() / flux.len() as f64)
        .max(1e-8);
    let duration = samples.len() as f64 / rate;
    let windows = (duration / 20.).ceil() as usize;
    let mut fits = Vec::new();
    for index in 0..windows {
        let begin = index as f64 * 20.;
        let end = (begin + 20.).min(duration);
        let first = current.beat_at(begin * rate).ceil() as i64;
        let last = current.beat_at(end * rate).ceil() as i64;
        let mut offsets = Vec::new();
        for beat in first..last {
            let frame = current.frame_at(beat as f64);
            let radius = rate * 0.08_f64.min(9. / current.local_bpm(frame));
            let left = ((frame - radius) / hop as f64).ceil().max(1.) as usize;
            let right = (((frame + radius) / hop as f64) as usize).min(flux.len() - 2);
            // The strongest transient can be a later lobe of the same kick.
            // Match the nearest substantial peak to the unmodified beat.
            let peaks = (left..=right).filter(|&i| {
                flux[i] > threshold && flux[i] >= flux[i - 1] && flux[i] > flux[i + 1]
            });
            let maximum = peaks.clone().map(|i| flux[i]).fold(0., f64::max);
            let distance = |i: usize| ((i * hop) as f64 - frame).abs();
            let best = peaks
                .filter(|&i| flux[i] >= maximum * 0.5)
                .min_by(|&a, &b| distance(a).total_cmp(&distance(b)));
            if let Some(i) = best {
                offsets.push(((i * hop) as f64 - frame) / rate);
            }
        }
        if offsets.len() < 8 || offsets.len() * 2 < (last - first) as usize {
            continue;
        }
        let offset = percentile(offsets.clone(), 0.5);
        let mad = percentile(offsets.iter().map(|x| (x - offset).abs()).collect(), 0.5);
        if mad <= 0.018 {
            fits.push((index, ((first + last) / 2) as f64, offset));
        }
    }
    let early = fits
        .iter()
        .filter(|(i, _, _)| *i < 9)
        .map(|p| p.2)
        .collect::<Vec<_>>();
    if fits.len() * 4 < windows * 3 || early.len() < 2 || fits.last()?.0 + 2 < windows {
        return None;
    }
    let baseline = percentile(early, 0.5);
    let beat = 4. * (current.beat_at(0.) / 4.).ceil();
    let first = Point {
        beat,
        time: current.frame_at(beat) / rate,
    };
    let mut points = vec![first];
    for (_, b, offset) in fits {
        if b > beat {
            points.push(Point {
                beat: b,
                time: current.frame_at(b) / rate + offset - baseline,
            });
        }
    }
    let mut keep = vec![first];
    simplify(&points, &mut keep)?;
    if keep.len() < 3 {
        return None;
    }
    let mut segments = Vec::new();
    for pair in keep.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let bpm = 60. * (b.beat - a.beat) / (b.time - a.time);
        if !(30.0..=300.).contains(&bpm) || a.time >= duration {
            return None;
        }
        segments.push((a.time, bpm));
    }
    Some((first.time, segments))
}
