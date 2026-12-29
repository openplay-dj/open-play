use super::super::{Engine, tests::track};
fn close(actual: [f32; 2], expected: [f32; 2]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-5),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn monitor_bus_separates_the_pre_fader_signal_and_smooths_changes() {
    let mut e = Engine {
        master: 1.,
        crossfade: -1.,
        cue_mix: 0.,
        ..Default::default()
    };
    let a = &mut e.decks[0];
    a.load(track(8000, 120., |_| [0.25, 0.125]));
    a.gain = 1.;
    a.toggle();
    let d = &mut e.decks[3];
    d.load(track(8000, 120., |_| [-0.125, -0.25]));
    d.muted = true;
    d.gain = 0.;
    d.headphone = true;
    d.toggle();
    let mut master = [[0.; 2]; 320];
    let mut phones = master;
    e.render_with_cue(&mut master, &mut phones, 8000);
    assert!(master.iter().all(|p| *p == [0.25, 0.125]));
    assert!(phones.iter().all(|p| *p == [-0.125, -0.25]));
    assert_eq!(e.peaks[3], 0.);
    assert_eq!(e.decks[3].position, 320.);
    e.decks[3].trim_db = 20. * 2f32.log10();
    e.render_with_cue(&mut master[..40], &mut phones[..40], 8000);
    close(phones[39], [-0.1875, -0.375]);
    e.decks[3].headphone = false;
    e.render_with_cue(&mut master[..80], &mut phones[..80], 8000);
    close(phones[39], [-0.09375, -0.1875]);
    close(phones[79], [0.; 2]);
    e.decks[3].headphone = true;
    e.cue_mix = 0.5;
    e.cue_split = true;
    e.render_with_cue(&mut master, &mut phones, 8000);
    close(phones[79], [-0.1875, 0.09375]);
    e.cue_master = true;
    e.render_with_cue(&mut master, &mut phones, 8000);
    close(phones[79], master[79]);
    e.cue_level = 0.;
    e.render_with_cue(&mut master, &mut phones, 8000);
    close(phones[39], [0.125, 0.0625]);
    close(phones[79], [0.; 2]);
    assert!(master.iter().all(|p| *p == [0.25, 0.125]));
    e.cue_split = false;
    e.cue_master = false;
    e.cue_level = 0.1;
    e.cue_mix = 0.;
    e.decks[0].headphone = true;
    e.decks[3].eq = [-20. * 2f32.log10(); 3];
    // Let the shelf settle across uneven callback boundaries.
    for block in [128, 187, 320, 320, 320, 320] {
        e.render_with_cue(&mut master[..block], &mut phones[..block], 8000);
    }
    close(phones[319], [0.125, -0.125]);
    e.decks[3].pause();
    e.decks[0].headphone = false;
    e.double(0, 3).unwrap();
    assert!(e.decks[3].headphone && !e.decks[0].headphone);
    e.decks[3].pause();
    e.decks[3].unload().unwrap();
    assert!(e.decks[3].headphone);
}
