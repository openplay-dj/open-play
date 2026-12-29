use super::{Grid, witness};

const WINDOW: f64 = 20.;
const BASELINE: f64 = 180.;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Review {
    pub windows: usize,
    pub total: usize,
    pub events: usize,
    pub reliable: bool,
    pub offset_ms: f64,
    pub drift_ms: Option<f64>,
    pub before_p95: f64,
    pub proposed_p95: f64,
    pub improved: bool,
}

struct Section {
    index: usize,
    current: f64,
    proposed: f64,
}

pub(super) fn percentile(mut values: Vec<f64>, q: f64) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let at = (values.len() - 1) as f64 * q;
    let low = values[at.floor() as usize];
    low + (values[at.ceil() as usize] - low) * at.fract()
}

/// The detector never sees the grids. Both versions must explain the same
/// events with the same beat numbers, including after breaks and tempo shifts.
pub(crate) fn check(samples: &[[f32; 2]], current: &Grid) -> (Review, Vec<(f64, f64)>) {
    let events = witness::attacks(samples, current.rate);
    let report = compare(&events, samples.len(), current, current);
    if report.drift_ms.is_some()
        && let Some((anchor, sections)) = super::proposal::fit(samples, current)
        && let Some(base) = Grid::fixed(sections[0].1, anchor * current.rate as f64, current.rate)
        && let Some(proposed) = base.warped(
            sections
                .iter()
                .skip(1)
                .map(|&(s, b)| (s * current.rate as f64, b)),
        )
    {
        let verdict = compare(&events, samples.len(), current, &proposed);
        if verdict.improved {
            return (verdict, sections);
        }
    }
    (report, Vec::new())
}

fn compare(events: &[f64], frames: usize, current: &Grid, proposed: &Grid) -> Review {
    let rate = current.rate as f64;
    let unit = 1000. / rate;
    let mut result = Review {
        total: (frames as f64 / (rate * WINDOW)).ceil() as usize,
        ..Default::default()
    };
    let origin = (proposed.beat_at(0.) - current.beat_at(0.)).round();
    let mut sections = Vec::new();
    let mut cursor = 0;
    let mut compatible = true;
    for index in 0..result.total {
        let start = index as f64 * WINDOW * rate;
        let end = (start + WINDOW * rate).min(frames as f64);
        let first = current.beat_at(start).ceil() as i64;
        let last = current.beat_at(end).ceil() as i64;
        let mut old = Vec::new();
        let mut new = Vec::new();
        for beat in first..last {
            let frame = current.frame_at(beat as f64);
            let bpm = current.local_bpm(frame);
            compatible &= (proposed.local_bpm(frame) / bpm - 1.).abs() <= 0.02;
            let radius = rate * (0.08_f64).min(9. / bpm);
            while cursor < events.len() && events[cursor] < frame - radius {
                cursor += 1;
            }
            let mut best = None;
            while cursor < events.len() && events[cursor] <= frame + radius {
                let t = events[cursor];
                if best.is_none_or(|v: f64| (t - frame).abs() < (v - frame).abs()) {
                    best = Some(t);
                }
                cursor += 1;
            }
            if let Some(t) = best {
                old.push((t - frame) * unit);
                new.push((t - proposed.frame_at(beat as f64 + origin)) * unit);
            }
        }
        if old.len() < 8 || old.len() * 2 < (last - first) as usize {
            continue;
        }
        let current = percentile(old.clone(), 0.5);
        let spread = percentile(old.iter().map(|x| (x - current).abs()).collect(), 0.5);
        if spread <= 18. {
            result.events += old.len();
            sections.push(Section {
                index,
                current,
                proposed: percentile(new, 0.5),
            });
        }
    }
    result.windows = sections.len();
    let baseline: Vec<_> = sections
        .iter()
        .filter(|s| (s.index + 1) as f64 * WINDOW <= BASELINE)
        .map(|s| s.current)
        .collect();
    if result.events < 100
        || result.windows < 3
        || baseline.len() < 2
        || result.windows * 4 < result.total * 3
    {
        return result;
    }
    result.reliable = true;
    result.offset_ms = percentile(baseline, 0.5);
    let mut tail_pair = false;
    for pair in sections.windows(2) {
        let a = pair[0].current - result.offset_ms;
        let b = pair[1].current - result.offset_ms;
        if pair[1].index == pair[0].index + 1 && a.abs() > 10. && b.abs() > 10. && a * b > 0. {
            let worst = result.drift_ms.unwrap_or(0.).max(a.abs()).max(b.abs());
            result.drift_ms = Some(worst);
            tail_pair |= pair[0].index as f64 * WINDOW >= BASELINE;
        }
    }
    let old = |q| percentile(sections.iter().map(|s| s.current.abs()).collect(), q);
    let new = |q| percentile(sections.iter().map(|s| s.proposed.abs()).collect(), q);
    result.before_p95 = old(0.95);
    result.proposed_p95 = new(0.95);
    let median_gain = old(0.5) - new(0.5);
    let tail_gain = result.before_p95 - result.proposed_p95;
    // Never suggest replacing edits on a different pulse level, a single
    // displaced section, or an unsupported long tail.
    let supported_end = sections
        .last()
        .is_some_and(|s| frames as f64 / rate - (s.index + 1) as f64 * WINDOW <= WINDOW);
    result.improved = compatible
        && supported_end
        && tail_pair
        && median_gain >= -3.
        && tail_gain >= -3.
        && (median_gain > 3. || tail_gain > 5.);
    result
}

#[test]
#[ignore = "read-only full-track comparison on OPEN_PLAY_TEST_TRACKS"]
fn inspect_local_drift() {
    let tracks = std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap();
    for (i, path) in std::env::split_paths(&tracks).enumerate() {
        let t = crate::media::decode(&path).unwrap();
        let Some(g) = &t.grid else {
            println!("#{i} no estimate");
            continue;
        };
        let start = std::time::Instant::now();
        let (live, sections) = check(&t.samples, g);
        println!(
            "#{i} {:.1}s {:.4} BPM {:?} {live:?} proposed sections {}",
            t.samples.len() as f64 / t.rate as f64,
            g.bpm,
            start.elapsed(),
            sections.len()
        );
        assert_eq!(!sections.is_empty(), live.improved);
        if live.improved {
            assert!(live.reliable && live.drift_ms.is_some());
            assert!(live.proposed_p95 <= live.before_p95 + 3.);
        }
    }
}

#[test]
fn drift_needs_adjacent_sections_and_tail_evidence() {
    let grid = Grid::fixed(120., 0., 8000).unwrap();
    let events = |start: usize, end: usize, delta: f64| {
        (0..640)
            .map(|b| b as f64 * 4000. + if (start..end).contains(&b) { delta } else { 0. })
            .collect::<Vec<_>>()
    };
    let inspect = |v: &[f64]| compare(v, 320 * 8000, &grid, &grid);
    let offset = inspect(&events(0, 640, 240.));
    assert!(offset.reliable && offset.drift_ms.is_none());
    assert_eq!(offset.offset_ms, 30.);
    assert!(inspect(&events(400, 440, 240.)).drift_ms.is_none());
    assert_eq!(inspect(&events(400, 480, 240.)).drift_ms, Some(30.));
    assert!(!inspect(&events(0, 640, 0.)[..360]).reliable);
    let sparse = events(400, 480, 240.);
    assert!(!compare(&sparse[..520], 320 * 8000, &grid, &grid.shifted(240.)).improved);
}

#[test]
fn steady_beats_do_not_drift_when_a_louder_neighbor_appears() {
    let grid = Grid::fixed(120., 1000., 8000).unwrap();
    for offset in [-360, 360] {
        let mut samples = vec![[0.; 2]; 320 * 8000];
        for beat in 0..640 {
            let at: usize = 1000 + beat * 4000;
            samples[at] = [0.65, -0.65];
            if beat >= 360 {
                samples[at.checked_add_signed(offset).unwrap()] = [1., -1.];
            }
        }
        let (review, segments) = check(&samples, &grid);
        println!("Steady beat with neighbor {offset} frames {review:?}");
        assert!(review.reliable && review.drift_ms.is_none() && segments.is_empty());
        assert!(super::proposal::fit(&samples, &grid).is_none());
    }
}

#[test]
fn one_late_section_cannot_borrow_support_from_the_baseline() {
    let grid = Grid::fixed(120., 0., 8000).unwrap();
    let events: Vec<_> = (0..640)
        .map(|b| b as f64 * 4000. + if (320..400).contains(&b) { 240. } else { 0. })
        .collect();
    let corrected = grid
        .warped([
            (310. * 4000., 120. * 10. / 10.06),
            (320. * 4000. + 240., 120.),
            (400. * 4000. + 240., 120. * 10. / 9.94),
            (410. * 4000., 120.),
        ])
        .unwrap();
    let report = compare(&events, 320 * 8000, &grid, &corrected);
    assert!(
        report.reliable
            && report.drift_ms == Some(30.)
            && report.proposed_p95 < report.before_p95 - 5.
    );
    assert!(!report.improved);
}
