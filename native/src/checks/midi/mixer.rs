use super::*;

fn setup() -> (Studio, impl FnMut(&mut Studio, u8, u8, u8)) {
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.cue_output);
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    // Distinct stereo sides make a wrong-deck change visible in the master.
    for (d, sample) in [[0.125, 0.], [0., 0.125], [0.; 2], [0.; 2]]
        .into_iter()
        .enumerate()
    {
        let track = std::sync::Arc::new(media::Track {
            samples: vec![sample; 8192],
            rate: 48_000,
            key: None,
            grid: None,
            tags: Default::default(),
            overview: vec![],
            detail: Default::default(),
        });
        app.loaded[d] = Some(format!("deck-{d}.wav").into());
        app.audio.edit(|e| e.decks[d].load(track));
    }
    (
        app,
        move |app: &mut Studio, channel: u8, cc: u8, value: u8| {
            assert!(send(&[0xb0 + (channel - 1), cc, value]));
            app.poll_midi();
        },
    )
}

fn check_mix(app: &Studio, expected: [f32; 2]) {
    app.audio.edit(|e| {
        assert!(e.decks.iter().all(|d| !d.playing));
        e.master = 1.;
        for deck in &mut e.decks[..2] {
            deck.toggle();
        }
        let mut out = [[0.; 2]; 512];
        e.render(&mut out, 48_000);
        for deck in &mut e.decks[..2] {
            deck.pause();
        }
        for frame in &out[256..] {
            for i in 0..2 {
                assert!(
                    (frame[i] - expected[i]).abs() < 1e-5,
                    "{frame:?} vs {expected:?}"
                );
            }
        }
    });
}

#[test]
fn midi_mixer_crossfade_trim_and_channel_levels_reach_muted_master() {
    let (mut app, mut cc) = setup();
    cc(&mut app, 1, 0, 0);
    assert_eq!(app.audio.edit(|e| e.crossfade), 0.);
    for channel in [2, 3] {
        cc(&mut app, channel, 0, 102);
        cc(&mut app, channel, 0, 127);
    }
    cc(&mut app, 1, 0, 64);
    assert_eq!(app.audio.edit(|e| e.crossfade), 0.);
    check_mix(&app, [0.125, 0.125]);
    cc(&mut app, 1, 0, 0);
    check_mix(&app, [0.125, 0.]);
    cc(&mut app, 1, 0, 127);
    check_mix(&app, [0., 0.125]);
    cc(&mut app, 1, 0, 64);
    cc(&mut app, 2, 5, 64);
    cc(&mut app, 2, 5, 32);
    check_mix(&app, [0.0625, 0.125]);
    cc(&mut app, 2, 5, 127);
    check_mix(&app, [0.25, 0.125]);
    cc(&mut app, 2, 5, 0);
    cc(&mut app, 3, 0, 0);
    assert_eq!(app.audio.edit(|e| e.decks[0].trim_db), -12.);
    check_mix(&app, [0.125 * 10_f32.powf(-12. / 20.), 0.]);
}

#[test]
fn midi_mixer_pickup_rearms_after_screen_edit_and_disconnect() {
    let (mut app, mut cc) = setup();
    let level = |app: &Studio| app.audio.edit(|e| e.decks[0].gain);
    cc(&mut app, 2, 0, 102);
    cc(&mut app, 2, 0, 0);
    assert_eq!(level(&app), 0.);
    app.audio.edit(|e| e.decks[0].gain = 0.5);
    cc(&mut app, 2, 0, 127);
    assert_eq!(level(&app), 0.5);
    cc(&mut app, 2, 0, 64);
    cc(&mut app, 2, 0, 0);
    assert_eq!(level(&app), 0.);
    app.audio.edit(|e| e.decks[0].trim_db = 9.);
    cc(&mut app, 2, 5, 64);
    cc(&mut app, 2, 5, 127);
    assert_eq!(app.audio.edit(|e| e.decks[0].trim_db), 9.);
    cc(&mut app, 1, 0, 64);
    app.mixer_settings(engine::MixerSettings {
        disabled: true,
        ..Default::default()
    });
    cc(&mut app, 1, 0, 0);
    app.mixer_settings(Default::default());
    cc(&mut app, 1, 0, 127);
    assert_eq!(app.audio.edit(|e| e.crossfade), 0.);
    app.disconnect_midi();
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    assert!(send(&[0xb1, 0, 127]));
    app.poll_midi();
    assert_eq!(level(&app), 0.);
    for mode in [
        Mapping::Hercules,
        Mapping::HerculesTransport,
        Mapping::PitchBend,
    ] {
        let (_input, mut send) = simulated(mode);
        assert!(!send(&[0xb0, 0, 0]));
        for n in 0..=5 {
            assert!(!send(&[0xb1, n, 127]));
        }
    }
}

#[test]
fn midi_mixer_eq_range_and_filter_follow_settings_without_spilling() {
    let (mut app, mut cc) = setup();
    cc(&mut app, 3, 1, 64);
    cc(&mut app, 3, 1, 127);
    assert_eq!(app.audio.edit(|e| e.decks[1].filter), 0.);
    app.mixer_settings(engine::MixerSettings {
        filters: true,
        ..Default::default()
    });
    cc(&mut app, 3, 1, 64);
    cc(&mut app, 3, 1, 0);
    assert_eq!(app.audio.edit(|e| e.decks[1].filter), -1.);
    cc(&mut app, 3, 1, 127);
    for (n, raw) in [(2, 0), (3, 32), (4, 127)] {
        cc(&mut app, 3, n, 64);
        cc(&mut app, 3, n, raw);
    }
    assert_eq!(app.audio.edit(|e| e.decks[1].eq), [-24., -12., 6.]);
    app.mixer_settings(engine::MixerSettings {
        filters: true,
        boost_12_db: true,
        ..Default::default()
    });
    cc(&mut app, 3, 3, 64);
    cc(&mut app, 3, 3, 127);
    app.audio.edit(|e| {
        assert_eq!(e.decks[1].eq, [-24., 12., 12.]);
        assert_eq!(e.decks[1].filter, 1.);
        for d in [0, 2, 3] {
            assert_eq!(e.decks[d].eq, [0.; 3]);
            assert_eq!(e.decks[d].filter, 0.);
            assert_eq!(e.decks[d].gain, 0.8);
        }
        assert!(e.decks.iter().all(|d| !d.playing));
    });
}
