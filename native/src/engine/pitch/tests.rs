use crate::engine::{Engine, tests::track};

const SOURCE: u32 = 44_100;
const OUTPUT: u32 = 48_000;
const TONE: f64 = 437.3;
const FRAMES: usize = 20_160;

// Measure complete cycles between rising zero crossings of the rendered audio.
// Require a negative excursion between crossings to ignore near-zero chatter.
fn measured_hz(samples: &[[f32; 2]]) -> f64 {
    let mut armed = false;
    let mut crossings = Vec::new();
    for (i, pair) in samples.windows(2).enumerate() {
        let (a, b) = (pair[0][0], pair[1][0]);
        armed |= a < -0.04;
        if armed && a < 0. && b >= 0. {
            crossings.push(i as f64 + f64::from(-a / (b - a)));
            armed = false;
        }
    }
    assert!(crossings.len() > 30, "insufficient tone at the mix output");
    let duration = crossings.last().unwrap() - crossings[0];
    (crossings.len() - 1) as f64 * f64::from(OUTPUT) / duration
}

fn check_window(e: &mut Engine, label: &str, rate: f64, hz: f64) {
    let before = e.decks[0].position;
    let mut out = vec![[0.; 2]; FRAMES];
    for chunk in out.chunks_mut(257) {
        e.render(chunk, OUTPUT);
    }
    assert!(out.iter().flatten().all(|x| x.is_finite()));
    // Skip the control transition for the frequency measurement only.
    let stable = &out[(OUTPUT / 10) as usize..];
    let measured = measured_hz(stable);
    let cents = 1200. * (measured / hz).log2();
    let motion = e.decks[0].position - before;
    let expected = FRAMES as f64 * rate * f64::from(SOURCE) / f64::from(OUTPUT);
    println!(
        "{label}: {measured:.2} Hz vs {hz:.2} ({cents:+.2} cents), {motion:.4} source frames vs {expected:.4}"
    );
    assert!(cents.abs() < 10., "{label}: incorrect pitch");
    assert!((motion - expected).abs() < 1e-4, "{label}: clock drift");
    assert!(e.decks[0].playing);
    // Both channels must use the same time map and preserve their polarity.
    assert!(stable.iter().all(|[l, r]| (0.5 * l + r).abs() < 1e-4));
}

#[test]
fn pitch_follows_controls_without_moving_the_sync_clock() {
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    e.decks[0].load(track(SOURCE, 120., |i| {
        let x = (std::f64::consts::TAU * TONE * i as f64 / f64::from(SOURCE)).sin() as f32 * 0.4;
        [x, -0.5 * x]
    }));
    e.decks[3].load(track(OUTPUT, 132., |_| [0.; 2]));
    e.decks[3].toggle();
    e.sync(0).unwrap();
    e.decks[0].toggle();

    check_window(&mut e, "Unlocked +10%", 1.1, TONE * 1.1);
    e.decks[0].set_pitch(true, 0).unwrap();
    check_window(&mut e, "Locked +10%", 1.1, TONE);
    e.set_rate(0, 0.9).unwrap();
    check_window(&mut e, "Locked -10%", 0.9, TONE);
    for shift in [7, -5, 0] {
        e.decks[0].set_pitch(true, shift).unwrap();
        let expected = TONE * 2_f64.powf(f64::from(shift) / 12.);
        check_window(&mut e, &format!("Shift {shift:+}"), 0.9, expected);
    }
    assert!(e.decks[0].synced && e.master_deck == Some(3));
    let beat = |i: usize| {
        e.decks[i]
            .grid
            .as_ref()
            .unwrap()
            .beat_at(e.decks[i].position)
    };
    assert!((beat(0) - beat(3)).abs() < 1e-7);
    e.toggle_reverse(0).unwrap();
    check_window(&mut e, "Reverse locked -10%", -0.9, TONE);
}

#[test]
fn pitch_limits_respect_loop_and_overlay_bounds() {
    let mut e = Engine {
        master: 1.,
        ..Engine::default()
    };
    let d = &mut e.decks[0];
    d.load(track(8000, 120., |i| {
        let y = if (8000..16000).contains(&i) {
            (std::f64::consts::TAU * 220. * i as f64 / 8000.).sin() as f32 * 0.4
        } else {
            0.9
        };
        [y, y]
    }));
    d.seek(1. / 3.);
    d.recall_loop(1., 2.).unwrap();
    d.set_pitch(true, 24).unwrap();
    d.toggle();
    let mut out = vec![[0.; 2]; OUTPUT as usize * 2];
    e.render(&mut out, OUTPUT);
    let hz = measured_hz(&out[4800..38400]);
    println!("+24 loop: {hz:.3} Hz vs 880 Hz");
    assert!((hz - 880.).abs() < 0.3);
    assert!(out.iter().flatten().all(|v| v.abs() < 0.48));
    let d = &mut e.decks[0];
    d.key_sync = true;
    assert!(d.set_pitch(false, 25).is_err() && d.set_pitch(false, -25).is_err());
    assert!(d.key_lock && d.key_sync && d.key_shift == 24 && d.playing);
    d.set_pitch(true, -24).unwrap();
    e.render(&mut out, OUTPUT);
    let hz = measured_hz(&out[4800..38400]);
    println!("-24 loop: {hz:.3} Hz vs 55 Hz");
    assert!((hz - 55.).abs() < 0.3);
    e.decks[0].set_pitch(true, 12).unwrap();
    e.decks[0].begin_censor().unwrap();
    e.render(&mut out, OUTPUT);
    assert!((measured_hz(&out[4800..38400]) - 440.).abs() < 0.5);
    e.decks[0].end_censor();
    e.render(&mut out[..256], OUTPUT);
    e.decks[0].begin_roll(1.).unwrap();
    e.render(&mut out, OUTPUT);
    assert!((measured_hz(&out[4800..21000]) - 440.).abs() < 0.5);
}

#[test]
fn keyed_pad_holds_pitch_when_the_backing_grid_changes_speed() {
    for slice in [false, true] {
        let mut engine = Engine {
            master: 1.,
            ..Engine::default()
        };
        let d = &mut engine.decks[0];
        d.load(track(OUTPUT, 120., |i| {
            let tone = (std::f64::consts::TAU * TONE * i as f64 / f64::from(OUTPUT)).sin();
            [tone as f32 * 0.4; 2]
        }));
        d.grid = Some(std::sync::Arc::new(
            d.grid.as_ref().unwrap().warped([(24000., 150.)]).unwrap(),
        ));
        d.set_pitch(true, 0).unwrap();
        d.toggle();
        if slice {
            d.begin_slice(8, 1, 0).unwrap();
        } else {
            d.begin_roll(1.).unwrap();
        }
        let mut out = vec![[0.; 2]; 42000];
        engine.render(&mut out, OUTPUT);
        let hz = measured_hz(&out[28000..]);
        println!("Slicer={slice}, 120 to 150 BPM: {hz:.2} Hz for a {TONE} Hz tone");
        assert!((1200. * (hz / TONE).log2()).abs() < 10.);
        assert_eq!(engine.decks[0].position, 42000.);
    }
}
