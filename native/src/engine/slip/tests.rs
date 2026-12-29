use crate::engine::{Engine, tests::track};

fn fixture() -> Engine {
    let mut engine = Engine {
        master: 1.,
        equal_power: false,
        ..Engine::default()
    };
    let d = &mut engine.decks[0];
    d.gain = 1.;
    d.load(track(8000, 120., |i| [i as f32 / 32000.; 2]));
    d.position = 12000.;
    d.toggle();
    engine
}

#[test]
fn held_censor_moves_the_output_backward_then_rejoins_the_synced_timeline() {
    let mut e = fixture();
    let master = &mut e.decks[3];
    master.load(track(8000, 120., |_| [0.; 2]));
    master.position = 12000.;
    master.toggle();
    e.select_master(3).unwrap();
    e.sync(0).unwrap();
    e.decks[0].begin_censor().unwrap();
    let mut x = [[0.; 2]; 2048];
    e.render(&mut x, 8000);
    assert!(e.decks[0].synced);
    for i in [16, 512, 2047] {
        assert!((x[i][0] - (11999 - i) as f32 / 32000.).abs() < 1e-6);
    }
    assert!(e.toggle_reverse(0).is_err());
    e.decks[0].end_censor();
    e.render(&mut x[..128], 8000);
    assert!((x[127][0] - 14175. / 32000.).abs() < 1e-6, "{}", x[127][0]);
    assert_eq!(e.master_deck, Some(3));
    assert!((e.decks[0].position - e.decks[3].position).abs() < 1e-6);
}

#[test]
fn slip_reverse_and_censor_are_independent_and_respect_an_existing_loop() {
    let mut e = fixture();
    let d = &mut e.decks[0];
    d.pause();
    d.recall_loop(0.5, 1.0).unwrap();
    d.position = 4016.;
    d.toggle();
    d.set_slip(true);
    e.toggle_reverse(0).unwrap();
    assert!(e.decks[0].slip_reverse() && !e.decks[0].reverse);
    assert!(e.decks[0].begin_censor().is_err());
    e.decks[0].end_censor();
    let mut x = vec![[0.; 2]; 4050];
    e.render(&mut x, 8000);
    assert!((x[16][0] - x[15][0]).abs() < 1e-5);
    assert!((x[4049][0] - 7966. / 32000.).abs() < 1e-6);
    assert_eq!(e.decks[0].position, 4066.);
    e.toggle_reverse(0).unwrap();
    e.render(&mut x[..36], 8000);
    assert!((x[35][0] - 4101. / 32000.).abs() < 1e-6);
    let d = &mut e.decks[0];
    assert!(!d.slip_reverse() && d.playing);
    d.begin_censor().unwrap();
    d.set_slip(false);
    assert!(d.censoring());
    d.pause();
    assert!(!d.censoring());
    d.toggle();
    assert!(d.loop_range().is_some());
}

#[test]
fn no_wrapping_or_dry_leak_on_censor_at_start_and_no_stale_hold_at_eof() {
    let mut e = fixture();
    e.decks[0].position = 64.;
    e.decks[0].begin_censor().unwrap();
    let mut x = [[0.; 2]; 160];
    e.render(&mut x, 8000);
    assert!(x[64..].iter().all(|s| s == &[0.; 2]));
    let d = &mut e.decks[0];
    d.seek(23990. / 24000.);
    assert!(!d.censoring());
    d.begin_censor().unwrap();
    e.render(&mut x, 8000);
    let d = &mut e.decks[0];
    assert!(!d.playing && !d.censoring());
    d.set_slip(true);
    d.load(track(8000, 120., |_| [0.; 2]));
    assert!(!d.slip);
    d.end_censor();
    assert!(!d.playing && d.position == 0.);
}

#[test]
fn slip_loop_rejoins_master_after_resize_exit_and_slip_off() {
    let mut e = fixture();
    e.decks[1].load(track(8000, 120., |_| [0.; 2]));
    e.decks[1].position = 12000.;
    e.decks[1].toggle();
    e.select_master(1).unwrap();
    e.sync(0).unwrap();
    let d = &mut e.decks[0];
    d.set_slip(true);
    d.set_loop_beats(2).unwrap();
    d.toggle_loop().unwrap();
    let mut block = vec![[0.; 2]; 9100];
    e.render(&mut block, 8000);
    assert!((block[9000][0] - 13000. / 32000.).abs() < 1e-5);
    let d = &mut e.decks[0];
    assert_eq!(d.loop_range(), Some((12000., 20000.)));
    d.set_loop_beats(1).unwrap();
    assert_eq!(d.loop_range(), Some((12000., 16000.)));
    d.toggle_loop().unwrap();
    e.render(&mut block[..80], 8000);
    assert!((block[79][0] - 21179. / 32000.).abs() < 1e-5);
    assert_eq!(e.decks[0].position, e.decks[1].position);
    let d = &mut e.decks[0];
    d.seek(0.25);
    d.toggle_loop().unwrap();
    d.set_slip(false);
    assert!(d.synced && !d.rolling() && d.loop_range().is_none());
}
