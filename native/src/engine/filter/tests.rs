use super::*;

fn measure(value: f32, hz: f64) -> f64 {
    let mut filter = Filter::default();
    let mut energy = 0.;
    for i in 0..9600 {
        if i % 127 == 0 {
            filter.prepare(value, 48000);
        }
        let input = (2. * PI * hz * i as f64 / 48000.).sin() as f32;
        let [left, right] = filter.process([input, 0.]);
        assert_eq!(right, 0.);
        if i >= 4800 {
            energy += f64::from(left).powi(2);
        }
    }
    (energy / 2400.).sqrt()
}

#[test]
fn filter_sweep_passes_one_band_and_attenuates_the_other() {
    // Mid-travel cutoffs are about 1095 Hz (LP) and 632 Hz (HP).
    for (value, pass, reject) in [(-0.5, 100., 10000.), (0.5, 10000., 50.)] {
        let wanted = measure(value, pass);
        let unwanted = measure(value, reject);
        assert!((wanted - 1.).abs() < 0.02, "{value}: gain {wanted}");
        assert!(unwanted < 0.02, "{value}: leakage {unwanted}");
    }
}

#[test]
fn filter_reversals_stay_bounded_and_reach_exact_bypass() {
    for rate in [8000, 44100, 48000, 192000] {
        let mut filter = Filter::default();
        filter.prepare(0., rate);
        let dry = [0.4, -0.4];
        assert_eq!(filter.process(dry), dry);
        for n in 0..128 {
            filter.prepare([1., 0.1, -1., -0.1][n % 4], rate);
            for i in 0..37 {
                let x = if i % 2 == 0 { dry } else { [-0.5, 0.5] };
                let [left, right] = filter.process(x);
                assert!(left.abs() < 4. && left == -right);
            }
        }
        for i in 0..rate / 100 {
            if i % 31 == 0 {
                filter.prepare(0., rate);
            }
            let out = filter.process(dry);
            if i + 1 == rate / 100 {
                assert_eq!(out, dry);
            }
        }
        assert_eq!(filter.process([0.; 2]), [0.; 2]);
        filter.prepare(-0.5, rate);
        filter.prepare(f32::NAN, rate);
        for _ in 0..rate / 100 {
            filter.process(dry);
        }
        assert_eq!(filter.process(dry), dry);
    }
}
