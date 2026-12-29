use super::Engine;
use crate::engine::tests::track;
use std::f64::consts::TAU;

fn rms_db(samples: &[[f32; 2]], side: usize) -> f64 {
    let power = samples
        .iter()
        .map(|x| f64::from(x[side]).powi(2))
        .sum::<f64>()
        / samples.len() as f64;
    10. * (power / 0.005).log10()
}

#[test]
fn three_band_eq_matches_original_mixer() {
    // Measured via getFrequencyResponse on prototype/engine.js's three
    // cascaded BiquadFilterNodes. Check settled audio through the two taps.
    let mut worst = 0_f64;
    for (rate, eq, hz, expected) in [
        (48000, [-24., 0., 0.], [60., 250.], [-23.7784, -12.]),
        (44100, [0., -24., 0.], [1000., 4000.], [-24., -4.9724]),
        (48000, [0., 0., -24.], [4000., 10000.], [-12., -23.0851]),
        (44100, [6., -12., 3.], [125., 2000.], [5.1264, -5.5351]),
    ] {
        let mut engine = Engine {
            master: 1.,
            cue_mix: 0.,
            ..Default::default()
        };
        let d = &mut engine.decks[1];
        d.load(track(rate, 130., |i| {
            hz.map(|f| 0.1 * (i as f64 * TAU * f / rate as f64).sin() as f32)
        }));
        d.eq = eq;
        d.headphone = true;
        d.gain = 1.;
        d.toggle();
        let mut out = vec![[0.; 2]; rate as usize * 3 / 10];
        let mut cue = out.clone();
        engine.render_with_cue(&mut out, &mut cue, rate);
        let levels = [0, 1].map(|i| rms_db(&out[rate as usize / 10..], i));
        eprintln!("{rate} Hz EQ {eq:?}, probes {hz:?}, dB {levels:.3?} vs {expected:?}");
        for (i, db) in expected.into_iter().enumerate() {
            worst = worst.max((levels[i] - db).abs());
            assert!((rms_db(&cue[rate as usize / 10..], i) - levels[i]).abs() < 0.001);
        }
    }
    assert!(worst < 0.05, "EQ deviation {worst:.2} dB");
}

#[test]
fn manual_mix_bass_swap_keeps_rate_phase_and_bus_ownership() {
    // Split DC probes identify the two channels independently of the song.
    let mut e = Engine {
        master: 1.,
        crossfade: -1.,
        cue_mix: 0.,
        ..Default::default()
    };
    let hz = 48000;
    let rate = 132. / 130.;
    e.decks[0].load(track(hz, 132., |_| [0.25, 0.]));
    e.decks[1].load(track(hz, 130., |_| [0., 0.25]));
    e.decks[1].eq[0] = -24.;
    e.decks[1].headphone = true;
    e.set_rate(1, rate).unwrap();
    // Drop B ten milliseconds late. Hold H (+4%) for a quarter second.
    e.decks[0].toggle();
    e.render(&mut [[0.; 2]; 480], hz);
    e.decks[1].toggle();
    e.decks[1].set_hand_bend(0.04);
    let mut main = vec![[0.; 2]; 12000];
    let mut cue = main.clone();
    e.render_with_cue(&mut main, &mut cue, hz);
    e.decks[1].set_hand_bend(0.);
    let cut = 10_f32.powf(-24. / 20.);
    assert_eq!(main[11999], [0.2, 0.]);
    assert!((cue[11999][1] - 0.25 * cut).abs() < 1e-6);
    for (x, swap, levels) in [
        (-0.5, false, [1., 0.5 * cut]),
        (0., false, [1., cut]),
        (0., true, [cut, 1.]),
        (0.5, true, [0.5 * cut, 1.]),
        (1., true, [0., 1.]),
    ] {
        e.crossfade = x;
        if swap {
            e.decks[0].eq[0] = -24.;
            e.decks[1].eq[0] = 0.;
        }
        e.render_with_cue(&mut main, &mut cue, hz);
        let offset = (e.decks[1].position / rate - e.decks[0].position) / hz as f64;
        eprintln!(
            "x={x}, swapped={swap}, master={:?}, residual={offset:.9} s",
            main[11999]
        );
        assert!(offset.abs() < 1e-7);
        assert!(e.master_deck.is_none() && e.decks.iter().all(|d| !d.synced));
        assert_eq!([e.decks[0].rate, e.decks[1].rate], [1., rate]);
        for (sample, level) in main[11999].into_iter().zip(levels) {
            assert!((sample - 0.2 * level).abs() < 1e-5);
        }
    }
    e.decks[0].pause();
    e.decks[1].pause();
    e.render_with_cue(&mut main, &mut cue, hz);
    assert!(main.into_iter().chain(cue).all(|s| s == [0.; 2]));
}

#[test]
#[ignore = "four local tracks with compatible steady A/B grids, no output device"]
fn manual_transition_local_four() {
    let tracks = std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap();
    let mut e = Engine {
        master: 0.35,
        crossfade: -1.,
        cue_mix: 0.,
        ..Default::default()
    };
    for (i, path) in std::env::split_paths(&tracks).enumerate() {
        let d = &mut e.decks[i];
        d.load(std::sync::Arc::new(crate::media::decode(&path).unwrap()));
        d.position = d.grid.as_ref().unwrap().frame_at(64.);
        d.muted = i >= 2;
        if i != 1 {
            d.toggle();
        }
    }
    let bpm = e
        .decks
        .each_ref()
        .map(|d| d.grid.as_ref().unwrap().local_bpm(d.position));
    e.set_rate(1, bpm[0] / bpm[1]).unwrap();
    e.decks[1].headphone = true;
    e.decks[1].eq[0] = -24.;
    e.render(&mut [[0.; 2]; 480], 48_000);
    e.decks[1].toggle();
    let error = |e: &Engine| {
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        (beats[0] - beats[1]) * 60000. / bpm[0]
    };
    let late = error(&e);
    assert!((late - 10.).abs() < 0.001);
    let mut out = vec![[0.; 2]; 12000];
    let mut cue = out.clone();
    e.decks[1].set_hand_bend(0.04);
    e.render_with_cue(&mut out, &mut cue, 48000);
    e.decks[1].set_hand_bend(0.);
    let mut worst = error(&e).abs();
    let mut peak = 0_f32;
    let mut cue_peak = 0_f32;
    for step in 0..=32 {
        e.crossfade = (step as f32 - 16.) / 16.;
        if step == 16 {
            e.decks[0].eq[0] = -24.;
            e.decks[1].eq[0] = 0.;
        }
        let positions = e.decks.each_ref().map(|d| d.position);
        e.render_with_cue(&mut out, &mut cue, 48000);
        for (d, before) in e.decks.iter().zip(positions) {
            assert!(d.playing && !d.synced && d.position > before);
        }
        assert!(out.iter().chain(&cue).flatten().all(|v| v.is_finite()));
        worst = worst.max(error(&e).abs());
        peak = peak.max(e.master_peak);
        cue_peak = cue.iter().flatten().fold(cue_peak, |p, v| p.max(v.abs()));
    }
    eprintln!(
        "Source BPM {bpm:.4?}, B delay {late:.4} ms, worst measured grid error after nudge {worst:.6} ms, main peak {peak:.4}, headphone peak {cue_peak:.4}"
    );
    assert!(peak > 0. && peak < 1. && cue_peak > 0.);
    assert!(worst < 0.1);
    for d in &mut e.decks {
        d.pause();
    }
    e.render_with_cue(&mut out, &mut cue, 48000);
    assert!(out.into_iter().chain(cue).all(|s| s == [0.; 2]));
}
