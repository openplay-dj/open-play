use crate::engine::{Engine, tests::track};

#[test]
fn pitch_play_preserves_cue_repeat_and_advancing_slip() {
    let mut e = Engine::default();
    let d = &mut e.decks[2];
    d.load(track(8000, 120., |i| {
        [if i < 8000 { 0.3 } else { -0.3 }; 2]
    }));
    d.seek(0.5);
    d.cue_down();
    let cue = d.cue_fraction();
    d.repeat = true;
    e.pitch_pad(2, 2.99, -4).unwrap();
    let mut block = [[0.; 2]; 128];
    e.render(&mut block, 8000);
    let d = &e.decks[2];
    assert_eq!(d.cue_fraction(), cue);
    assert!(!d.playing && (d.position - 23920.).abs() < 0.01);
    e.pitch_pad(2, 0.5, 1).unwrap();
    e.pitch_pad(2, 0.25, 2).unwrap();
    e.render(&mut block, 8000);
    assert_eq!(e.decks[2].checkpoint_position(), 2000.);
    e.decks[2].toggle();
    e.decks[2].release_pitch();
    assert!(e.decks[2].playing && e.decks[2].position == 2128.);
    e.pitch_pad(2, 1.5, -3).unwrap();
    e.render(&mut block, 8000);
    e.decks[2].release_pitch();
    assert!(block.last().unwrap()[0] < 0.);
    assert_eq!(e.decks[2].position, 12128.);
    e.decks[0].load(track(8000, 120., |_| [0.; 2]));
    e.decks[0].seek(0.5);
    e.decks[0].toggle();
    e.sync(2).unwrap();
    e.decks[2].set_slip(true);
    e.render(&mut block, 8000);
    let start = e.decks[2].position;
    e.pitch_pad(2, 0.25, 3).unwrap();
    e.render(&mut block, 8000);
    assert!(block.last().unwrap()[0] > 0.);
    e.decks[2].release_pitch();
    e.render(&mut block, 8000);
    assert!(block.last().unwrap()[0] < 0.);
    let d = &e.decks[2];
    assert!(d.playing && d.synced && d.key_shift == 3 && d.key_lock);
    assert!((d.position - start - 256.).abs() < 1e-6);
    assert!(e.pitch_pad(2, f64::NAN, 4).is_err());
    e.pitch_pad(2, 0.25, -3).unwrap();
    e.decks[2].stop();
    e.decks[2].release_pitch();
    assert!(!e.decks[2].playing && e.decks[2].position == 0.);
}
