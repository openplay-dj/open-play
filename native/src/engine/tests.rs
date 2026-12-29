use super::*;

#[test]
fn four_decks_cue_latch_and_end() {
    let track = Arc::new(Track {
        samples: vec![[0.25, 0.], [0.25, -0.25], [0.25, 0.], [0.25, 0.]],
        rate: 24_000,
        overview: vec![],
        grid: None,
        detail: Default::default(),
        tags: Default::default(),
        key: None,
    });
    let mut engine = Engine {
        crossfade: -1.,
        master: 1.,
        ..Engine::default()
    };
    for deck in &mut engine.decks {
        deck.load(track.clone());
        deck.gain = 1.;
        deck.toggle();
    }
    engine.decks[2].gain = 0.5;
    let mut output = [[0.; 2]; 2];
    engine.render(&mut output, 48_000);
    assert_eq!(output, [[0.375, 0.], [0.375, -0.1875]]);
    assert_eq!(engine.peaks, [0.25, 0.25, 0.125, 0.25]);
    for deck in &mut engine.decks {
        deck.pause();
        assert_eq!(deck.fraction(), 0.25);
    }
    engine.crossfade = 1.;
    let d = &mut engine.decks[3];
    d.seek(0.5);
    d.cue_down();
    d.cue_up();
    assert_eq!(d.cue_fraction(), 0.5);
    d.cue_down();
    engine.render(&mut output, 48_000);
    assert_eq!(output, [[0.25, 0.]; 2]);
    let d = &mut engine.decks[3];
    d.cue_up();
    assert!(!d.playing);
    assert_eq!(d.fraction(), 0.5);
    d.cue_down();
    d.toggle();
    d.cue_up();
    assert!(d.playing);
    let mut tail = [[1.; 2]; 5];
    engine.render(&mut tail, 48_000);
    assert_eq!(tail[..4], [[0.25, 0.]; 4]);
    assert_eq!(tail[4], [0.; 2]);
    let d = &mut engine.decks[3];
    assert!(!d.playing);
    assert_eq!(d.fraction(), 1.);
    d.cue_down();
    d.cue_down();
    assert!(d.playing);
    d.load(track);
    d.toggle();
    d.cue_up();
    assert!(d.playing);
}

pub(super) fn track(rate: u32, bpm: f64, sample: impl Fn(usize) -> [f32; 2]) -> Arc<Track> {
    Arc::new(Track {
        samples: (0..rate as usize * 3).map(sample).collect(),
        rate,
        overview: vec![],
        grid: Grid::fixed(bpm, 0., rate).map(Arc::new),
        detail: Default::default(),
        tags: Default::default(),
        key: None,
    })
}

fn beat(deck: &Deck) -> f64 {
    deck.grid.as_ref().unwrap().beat_at(deck.position)
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-7, "{actual} != {expected}");
}

#[test]
fn four_decks_follow_d_and_relaunch_without_pressing_sync_again() {
    let mut e = Engine::default();
    for (d, (hz, bpm)) in e.decks.iter_mut().zip([
        (44_100, 126.),
        (24_000, 115.),
        (48_000, 125.),
        (48_000, 120.),
    ]) {
        d.load(track(hz, bpm, |_| [0.1; 2]));
    }
    e.decks[3].toggle();
    for i in 0..3 {
        e.sync(i).unwrap();
    }
    e.render(&mut [[0.; 2]; 8000], 48_000);
    assert_eq!(e.master_deck, Some(3));
    close(e.decks[0].rate, 120. / 126.);
    for d in &mut e.decks[..3] {
        assert!(!d.playing && d.synced && d.position == 0.);
        d.toggle();
    }
    e.render(&mut [[0.; 2]; 1234], 48_000);
    for d in &e.decks {
        close(beat(d), 9234. / 24000.);
    }
    e.decks[0].pause();
    e.decks[0].seek(0.5);
    e.set_rate(3, 1.03).unwrap();
    e.render(&mut [[0.; 2]; 3017], 48_000);
    e.decks[0].toggle();
    e.render(&mut [[0.; 2]; 544], 48_000);
    close(beat(&e.decks[0]), beat(&e.decks[3]) + 3.);
    close(e.decks[0].rate, 120. * 1.03 / 126.);
    e.decks[3].pause();
    e.transport_changed();
    assert_eq!(e.master_deck, Some(0));
    assert!(e.decks[1].synced && e.decks[2].synced);
    e.unsync(1);
    e.set_rate(1, 0.95).unwrap();
    assert!(!e.decks[1].synced && e.decks[2].synced);
    e.decks[2].load(track(24_000, 120., |_| [0.; 2]));
    assert!(!e.decks[2].synced && !e.decks[2].playing);
}

#[test]
fn playing_sync_blends_heads_and_preserves_master_samples_across_blocks() {
    let mut e = Engine {
        master: 1.,
        ..Default::default()
    };
    e.decks[0].load(track(48_000, 120., |i| {
        [if i % 24_000 == 0 { 0.5 } else { 0. }, 0.]
    }));
    e.decks[1].load(track(44_100, 126., |i| {
        [
            0.,
            if i < 3000 {
                -0.5
            } else if i % 21_000 == 0 {
                1.
            } else {
                0.5
            },
        ]
    }));
    for d in &mut e.decks[..2] {
        d.gain = 1.;
        d.toggle();
    }
    e.decks[0].position = 6000.;
    e.sync(1).unwrap();
    let mut frames = vec![[0.; 2]; 90_001];
    let (first, rest) = frames.split_at_mut(127);
    e.render(first, 48_000);
    e.render(rest, 48_000);
    for (i, f) in frames.iter().enumerate() {
        let phase = (i + 6000) % 24000;
        assert_eq!(f[0], if phase == 0 { 0.5 } else { 0. });
        // 21,000 source frames per 24,000 output frames. The samples
        // immediately beside each peak contain 1/8 of the pulse.
        let expected = match phase {
            0 => 1.,
            1 | 23999 => 0.5625,
            _ => (i as f32 / 240.).min(1.) - 0.5,
        };
        assert!((f[1] - expected).abs() < 1e-5, "frame {i}: {f:?}");
    }
    assert_eq!(e.decks[0].position, 96001.);
    assert_eq!(e.decks[0].rate, 1.);
}

#[test]
fn nudging_keeps_offset_until_explicit_realign_and_grid_updates_relock() {
    let mut e = Engine::default();
    for d in &mut e.decks[..2] {
        d.load(track(48_000, 120., |_| [0.25; 2]));
        d.toggle();
    }
    e.sync(1).unwrap();
    e.decks[1].bend = 0.04;
    e.render(&mut [[0.; 2]; 2400], 48_000);
    e.decks[1].bend = 0.;
    e.render(&mut [[0.; 2]; 500], 48_000);
    close(e.decks[1].position - e.decks[0].position, 96.);
    e.sync(1).unwrap();
    e.render(&mut [[0.; 2]; 300], 48_000);
    close(e.decks[1].position, e.decks[0].position);
    e.decks[0].grid = Grid::fixed(123., 1000., 48_000).map(Arc::new);
    e.grids_changed([true, false, false, false]);
    e.render(&mut [[0.; 2]; 300], 48_000);
    close(beat(&e.decks[0]), beat(&e.decks[1]));
    close(e.decks[1].rate, 123. / 120.);
    e.unsync(1);
    e.set_rate(0, 0.90).unwrap();
    close(e.decks[1].rate, 123. / 120.);
}

#[test]
fn refuses_missing_clock_or_impossible_tempo_without_mutating_transport() {
    let mut e = Engine::default();
    e.decks[0].load(track(8000, 120., |_| [0.; 2]));
    e.decks[1].load(track(8000, 29., |_| [0.; 2]));
    assert!(e.sync(1).is_err());
    assert!(e.select_master(0).is_err());
    e.decks[0].toggle();
    e.select_master(0).unwrap();
    e.decks[1].toggle();
    e.decks[1].position = 873.;
    assert!(e.sync(1).is_err());
    assert!(e.sync(0).is_err());
    e.decks[1].grid = None;
    assert!(e.sync(1).is_err());
    assert_eq!(e.master_deck, Some(0));
    assert!(!e.decks[1].synced && e.decks[1].playing);
    assert_eq!(e.decks[1].position, 873.);
    assert_eq!(e.decks[1].rate, 1.);
    e.set_rate(0, 5.).unwrap();
    assert_eq!(e.decks[0].rate, 4.);
    e.decks[0].stop();
    e.transport_changed();
    assert_eq!(e.master_deck, None);
}

#[test]
fn pause_both_and_restart_in_either_order_preserves_the_group() {
    let mut e = Engine::default();
    for d in &mut e.decks[..2] {
        d.load(track(48_000, 120., |_| [0.1; 2]));
        d.toggle();
    }
    e.sync(1).unwrap();
    for first in [0, 1] {
        for i in [0, 1] {
            e.decks[i].toggle();
            e.transport_changed();
        }
        let mut out = [[0.; 2]; 4000];
        e.render(&mut out, 48_000);
        assert!(out.iter().all(|&f| f == [0.; 2]));
        assert!(e.decks.iter().all(|d| !d.playing));
        e.decks[first].toggle();
        e.render(&mut out, 48_000);
        assert_eq!(e.master_deck, Some(first));
        assert!(!e.decks[1 - first].playing);
        e.decks[1 - first].toggle();
        e.render(&mut out, 48_000);
        close(beat(&e.decks[0]), beat(&e.decks[1]));
        assert!(e.decks[1 - first].synced);
    }
}

#[test]
fn follows_analyzed_tempo_changes_without_a_new_command() {
    let mut clicks = vec![[0.; 2]; 80 * 8000];
    let mut frame = 1347;
    for i in 0..156 {
        clicks[frame] = [1.; 2];
        frame += if i < 80 { 4000 } else { 3960 };
    }
    let mut e = Engine::default();
    for deck in &mut e.decks[..2] {
        let mut t = track(8000, 120., |_| [0.; 2]);
        Arc::get_mut(&mut t).unwrap().samples = clicks.clone();
        deck.load(t);
        deck.toggle();
    }
    e.decks[0].grid = crate::grid::analyze(&clicks, 8000).map(Arc::new);
    e.sync(1).unwrap();
    let start = beat(&e.decks[1]) - beat(&e.decks[0]);
    e.render(&mut vec![[0.; 2]; 70 * 8000], 8000);
    close(beat(&e.decks[1]) - beat(&e.decks[0]), start);
    assert!((e.decks[1].rate - 4000. / 3960.).abs() < 0.001);
}
