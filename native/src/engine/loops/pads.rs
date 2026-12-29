use super::super::{Engine, tests::track};

#[test]
fn fractional_pad_moves_loop_across_warp_and_preserves_slip_clock() {
    let mut e = Engine::default();
    let d = &mut e.decks[3];
    d.load(track(8000, 120., |_| [0.; 2]));
    d.position = 1320.;
    let short = 1. / 32.;
    d.auto_pad(short).unwrap();
    assert_eq!(d.loop_range(), Some((1250., 1375.)));
    assert_eq!(d.loop_beats, 4);
    let warped = d.grid.as_ref().unwrap().warped([(8000., 150.)]).unwrap();
    d.grid = Some(warped.into());
    e.grids_changed([false, false, false, true]);
    e.jump_pad(3, 0.5).unwrap();
    e.jump_pad(3, 2.).unwrap();
    assert!(e.jump_pad(3, -4.).is_err());
    let d = &mut e.decks[3];
    assert!(d.auto_pad(0.75).is_err());
    assert!(d.auto_pad(128.).is_err());
    assert_eq!(d.active_beats(), Some(short));
    assert_eq!(d.loop_range(), Some((10600., 10700.)));
    assert!((d.position - 10656.).abs() < 1e-6);
    d.auto_pad(short).unwrap();
    assert!(d.loop_range().is_none());

    d.position = 0.;
    d.toggle();
    d.set_slip(true);
    d.auto_pad(0.25).unwrap();
    e.render(&mut [[0.; 2]; 1070], 8000);
    let d = &mut e.decks[3];
    d.auto_pad(short).unwrap();
    assert!(d.slip_loop());
    assert_eq!(d.active_beats(), Some(short));
    assert_eq!(d.loop_range(), Some((0., 125.)));
    d.auto_pad(short).unwrap();
    assert!(!d.rolling() && d.active_beats().is_none());
    assert_eq!(d.position, 1070.);
}
