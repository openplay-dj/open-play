use crate::engine::{Engine, tests::track};
use std::sync::Arc;

fn loaded(bpms: [f64; 4]) -> Engine {
    let mut e = Engine::default();
    for (deck, bpm) in e.decks.iter_mut().zip(bpms) {
        deck.load(track(8000, bpm, |_| [0.1; 2]));
    }
    e
}

#[test]
fn sync_boundary_preserves_quantized_loop_lead_in() {
    let mut e = loaded([120.; 4]);
    for d in &mut e.decks {
        d.seek(0.15);
    }
    e.decks[0].toggle();
    for i in [1, 3] {
        let d = &mut e.decks[i];
        d.set_loop_beats(4).unwrap();
        d.toggle_loop().unwrap();
        assert_eq!(d.loop_range(), Some((4000., 20000.)));
        if i == 1 {
            d.toggle();
        }
        e.sync(i).unwrap();
        if i == 3 {
            e.decks[i].toggle();
            e.transport_changed();
        }
        assert_eq!(e.decks[i].position, 3600.);
    }
    e.render(&mut [[0.; 2]; 400], 8000);
    e.decks[0].position = 4000_f64.next_down();
    for i in [1, 3] {
        e.sync(i).unwrap();
        assert_eq!(e.decks[i].position, 4000.);
    }
}

#[test]
fn sync_boundary_edit_leaves_unrelated_scratch_loop_alone() {
    let mut e = loaded([120.; 4]);
    let d = &mut e.decks[3];
    d.set_loop_beats(1).unwrap();
    d.toggle_loop().unwrap();
    d.toggle();
    e.render(&mut [[0.; 2]; 200], 8000);
    e.begin_scratch(3).unwrap();
    e.decks[1].grid = crate::grid::Grid::fixed(122., 0., 8000).map(Arc::new);
    e.grids_changed([false, true, false, false]);
    assert!(e.decks[3].scratching());
    assert_eq!(e.decks[3].loop_range(), Some((0., 4000.)));
}

#[test]
fn sync_boundary_jump_preserves_master_tempo() {
    let mut e = loaded([120.; 4]);
    let grid = e.decks[0]
        .grid
        .as_ref()
        .unwrap()
        .warped([(16000., 150.)])
        .unwrap();
    e.decks[0].grid = Some(Arc::new(grid));
    for d in &mut e.decks {
        d.toggle();
    }
    for i in 1..4 {
        e.sync(i).unwrap();
    }
    e.render(&mut [[0.; 2]; 500], 8000);
    e.jump_beats(0, 4).unwrap();
    assert_eq!(e.decks[0].position, 16400.);
    assert_eq!(e.decks.each_ref().map(|d| d.rate), [0.8, 1., 1., 1.]);
}

#[test]
fn sync_boundary_new_pair_releases_paused_pair() {
    let mut e = loaded([120., 100., 150., 120.]);
    e.decks[0].toggle();
    e.sync(1).unwrap();
    e.decks[0].pause();
    e.transport_changed();
    e.decks[2].toggle();
    e.transport_changed();
    e.sync(3).unwrap();
    e.transport_changed();
    assert_eq!(e.decks.each_ref().map(|d| d.rate), [1., 1.2, 1., 1.25]);
    assert_eq!(
        e.decks.each_ref().map(|d| d.synced),
        [false, false, false, true]
    );
}

#[test]
fn sync_boundary_out_of_range_jump_leaves_group_in_place() {
    let mut e = loaded([120.; 4]);
    let grid = e.decks[0]
        .grid
        .as_ref()
        .unwrap()
        .warped([(16000., 300.)])
        .unwrap();
    e.decks[0].grid = Some(Arc::new(grid));
    e.set_rate(0, 0.5).unwrap();
    e.decks[0].toggle();
    e.sync(3).unwrap();
    assert!(e.jump_beats(0, 4).is_err());
    assert_eq!(e.decks[0].position, 0.);
    assert_eq!(e.decks[0].rate, 0.5);
    assert!(e.decks[3].synced && e.decks[3].armed);
}

#[test]
fn sync_bar_matches_original_positions_and_short_loop_fallback() {
    // At 120 BPM the master is 125 ms in and the followers are 625 ms in.
    // The original alignedBarPosition chooses 125 ms, or 2125 ms inside
    // the four-beat loop [500, 2500). Simple beat matching stays at 625 ms.
    for enabled in [false, true] {
        let mut e = loaded([120.; 4]);
        e.bar_sync = enabled;
        let a = &mut e.decks[0];
        a.position = 1000.;
        a.toggle();
        for i in 1..4 {
            let d = &mut e.decks[i];
            d.position = 5000.;
            if i > 1 {
                d.set_loop_beats(if i == 2 { 4 } else { 2 }).unwrap();
                d.toggle_loop().unwrap();
            }
            if i != 2 {
                d.toggle();
            }
            e.sync(i).unwrap();
        }
        assert_eq!(e.decks[2].position, 5000.);
        e.decks[2].toggle();
        e.transport_changed();
        let positions = e.decks.each_ref().map(|d| d.position);
        assert_eq!(
            positions,
            if enabled {
                [1000., 1000., 17000., 5000.]
            } else {
                [1000., 5000., 5000., 5000.]
            }
        );
        e.render(&mut [[0.; 2]; 128], 8000);
        for (deck, start) in e.decks.iter().zip(positions) {
            assert_eq!(deck.position, start + 128.);
        }
    }
}

#[test]
fn sync_bar_rejects_missing_phase_without_retiming() {
    let mut e = loaded([120., 60., 120., 120.]);
    e.bar_sync = true;
    e.decks[0].position = 14000.;
    e.decks[0].toggle();
    e.decks[1].toggle();
    assert!(e.sync(1).is_err());
    assert_eq!(e.decks[1].rate, 1.);
    assert_eq!(e.decks[1].position, 0.);
    assert!(!e.decks[1].synced);
    assert_eq!(e.master_deck, None);
}

// The device may ask for one buffer or split it exactly at the outgoing
// master’s end. The continuing mix must follow the same clock in both cases.
#[test]
fn sync_master_end_inside_buffer_preserves_the_last_tempo_and_phase() {
    fn render(parts: &[usize], warp_master: bool) -> Engine {
        let mut e = loaded([120., 120., 120., 99.]);
        let (index, marker) = if warp_master { (0, 23968.) } else { (1, 4000.) };
        let grid = e.decks[index]
            .grid
            .as_ref()
            .unwrap()
            .warped([(marker, 150.)])
            .unwrap();
        e.decks[index].grid = Some(Arc::new(grid));
        e.decks[0].position = 23936.;
        e.decks[0].toggle();
        for i in [1, 2] {
            e.decks[i].position = 3936.;
            e.sync(i).unwrap();
            e.decks[i].toggle();
        }
        e.decks[3].toggle();
        for &frames in parts {
            e.render(&mut vec![[0.; 2]; frames], 8000);
        }
        assert!(e.decks[0].take_natural_end());
        assert_eq!(e.master_deck, Some(1));
        assert!(e.decks[2].synced && !e.decks[3].synced);
        assert_eq!(e.decks[3].position, 256.);
        e
    }
    for warp in [true, false] {
        let single = render(&[256], warp);
        let split = render(&[32, 32, 192], warp);
        for i in [1, 2] {
            let d = &single.decks[i];
            let reference = &split.decks[i];
            let bpm = d.grid.as_ref().unwrap().local_bpm(d.position) * d.rate;
            eprintln!(
                "warp_master={warp} deck={i} position={} split={} bpm={bpm}",
                d.position, reference.position
            );
            assert!((d.position - reference.position).abs() < 1e-6);
            assert!((bpm - if warp { 150. } else { 120. }).abs() < 1e-6);
        }
    }
}
