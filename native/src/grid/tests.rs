use super::*;

#[test]
fn fixed_grid_is_invertible_before_and_after_a_shift() {
    let grid = Grid::fixed(120.1, 1721.25, 44100).unwrap();
    let moved = grid.shifted(-2000.5);
    for beat in [-40.2, 0., 1.1, 1000.7] {
        let frame = grid.frame_at(beat);
        assert!((moved.beat_at(frame - 2000.5) - beat).abs() < 1e-9);
        assert!((grid.local_bpm(frame) - 120.1).abs() < 1e-9);
    }
    assert!(Grid::fixed(f64::NAN, 0., 44100).is_none());
    assert!(Grid::fixed(0., 0., 48000).is_none());
    assert!(Grid::fixed(90., 0., 0).is_none());
}

#[test]
fn silence_and_nonrhythmic_audio_have_no_grid() {
    let mut samples = vec![[0.; 2]; 12 * 8000];
    assert!(analyze(&samples, 8000).is_none());
    samples[210] = [1., 1.];
    assert!(analyze(&samples, 8000).is_none());
    for (i, s) in samples.iter_mut().enumerate() {
        *s = [(std::f64::consts::TAU * 49. * i as f64 / 8000.).sin() as f32; 2];
    }
    assert!(analyze(&samples, 8000).is_none());
    let mut seed = 13u32;
    for s in &mut samples {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *s = [seed as i32 as f32 / i32::MAX as f32; 2];
    }
    assert!(analyze(&samples, 8000).is_none());
}

#[test]
fn follows_late_tempo_change_in_opposite_polarity_stereo() {
    let mut samples = vec![[0.; 2]; 240 * 8000];
    let mut at = 1347;
    let mut clicks = Vec::new();
    for i in 0..460 {
        samples[at] = [1., -1.];
        clicks.push(at as f64);
        at += if i < 380 { 4000 } else { 3960 };
    }
    let g = analyze(&samples, 8000).unwrap();
    assert!((g.bpm - 120.).abs() < 0.25);
    assert!((g.local_bpm(clicks[435]) - 60. * 8000. / 3960.).abs() < 0.1);
    for i in [0, 10, 180, 356, 412, 456] {
        let frame = g.frame_at(i as f64);
        assert!((frame - clicks[i]).abs() < 50., "beat {i} at {frame}");
    }
    let sections = g.draft_sections();
    let copy = Grid::fixed(sections[0].1, sections[0].0 * 8000., 8000)
        .unwrap()
        .warped(sections.iter().skip(1).map(|(s, bpm)| (s * 8000., *bpm)))
        .unwrap();
    assert!(sections.len() > 1);
    for beat in [-24., 0., 1.347, 378.8, 413.8, 580.5] {
        let shift = copy.beat_at(g.frame_at(beat)) - beat;
        assert!((shift - 4. * (shift / 4.).round()).abs() < 1e-8);
        assert!((g.beat_at(g.frame_at(beat)) - beat).abs() < 1e-9);
    }
}

#[test]
fn fractional_tempo_and_quiet_intro_keep_phase() {
    let rate = 44100;
    let bpm = 123.45;
    let period = 60. * rate as f64 / bpm;
    let mut samples = vec![[0.; 2]; 50 * rate as usize];
    for i in 7..100 {
        let at = (9240. + i as f64 * period).round() as usize;
        samples[at] = [0., if i % 2 == 0 { 1. } else { 0.5 }];
    }
    let grid = analyze(&samples, rate).unwrap();
    assert!((grid.bpm - bpm).abs() < 0.025);
    for i in [0., 29., 81., 99.] {
        assert!((grid.frame_at(i) - i * period - 9240.).abs() < 220.);
    }
}

#[test]
fn manual_sections_preserve_phase_at_changes_and_reject_collisions() {
    let original = Grid::fixed(120., 4000., 8000).unwrap();
    let g = original.warped([(4000., 90.), (16000., 144.)]).unwrap();
    assert_eq!(g.marker_frames().collect::<Vec<_>>(), [4000., 16000.]);
    assert_eq!(g.local_bpm(3999.), 120.);
    assert_eq!(g.local_bpm(4000.), 90.);
    assert_eq!(g.local_bpm(15999.), 90.);
    assert_eq!(g.local_bpm(16000.), 144.);
    assert_eq!(g.beat_at(4000.), 0.);
    assert_eq!(g.beat_at(16000.), 2.25);
    for x in [0., 3999., 4000., 4001., 15999., 16000., 16001., 50000.] {
        assert!((g.frame_at(g.beat_at(x)) - x).abs() < 1e-8);
    }
    assert!(original.warped([(12000., 90.), (12001., 144.)]).is_none());
    assert_eq!(original.local_bpm(16000.), 120.);
}

#[test]
fn reanalysis_range_selects_half_tempo_without_changing_imports() {
    let mut samples = vec![[0.; 2]; 8000 * 40];
    for at in (1280..samples.len()).step_by(4000) {
        samples[at] = [1., -1.];
    }
    let reanalyze = |min, max| BpmRange { min, max }.analyze(&samples, 8000);
    for (min, max) in [(0, 120), (30, 301), (90, 90), (190, 70), (130, 140)] {
        assert!(reanalyze(min, max).is_none());
    }
    for upper in [65, 119] {
        let half = reanalyze(55, upper).unwrap();
        assert!((half.bpm - 60.).abs() < 0.1);
    }
    let imported = analyze(&samples, 8000).unwrap();
    assert!((imported.bpm - 120.).abs() < 0.1);
    assert_eq!(
        imported.draft_sections(),
        BpmRange::default()
            .analyze(&samples, 8000)
            .unwrap()
            .draft_sections()
    );
}

#[test]
fn bounds_apply_before_picking_the_tempo_octave() {
    // At 200 hops/s a 63-hop pulse just exceeds 190 BPM. Its 126-hop
    // octave is supported by exactly the same transients.
    let mut samples = vec![[0.; 2]; 8000 * 40];
    for at in (1280..samples.len()).step_by(2520) {
        samples[at] = [1., -1.];
    }
    let reanalyze = |max| BpmRange { min: 80, max }.analyze(&samples, 8000);
    let estimates =
        [analyze(&samples, 8000), reanalyze(190), reanalyze(191)].map(|grid| grid.map(|g| g.bpm));
    let fast = 60. * 8000. / 2520.;
    for (actual, expected) in estimates.into_iter().zip([fast / 2., fast / 2., fast]) {
        assert!(
            actual.is_some_and(|bpm| (bpm - expected).abs() < 0.1),
            "import, max 190, max 191: {estimates:?}"
        );
    }
}
