use crate::engine::{Deck, tests::track};

#[test]
fn enable_retains_preroll_and_pause_but_recall_restarts() {
    let mut deck = Deck::default();
    deck.load(track(8000, 120., |_| [0.; 2]));
    for playing in [true, false] {
        for position in [4000., 12000., 16000., 20000.] {
            deck.pause();
            deck.seek(position / 24000.);
            if playing {
                deck.toggle();
            }
            deck.enable_loop(1., 2.).unwrap();
            let expected = if position >= 16000. { 8000. } else { position };
            assert_eq!(deck.position, if playing { expected } else { position });
            assert_eq!(deck.playing, playing);
            if !playing {
                deck.toggle();
            }
            assert_eq!(deck.position, expected);
            deck.pause();
            deck.recall_loop(1., 2.).unwrap();
            assert_eq!(deck.position, 8000.);
            assert!(!deck.playing);
        }
    }
}

#[test]
fn jog_stops_at_track_limits_and_one_millisecond() {
    let mut deck = Deck::default();
    deck.load(track(8000, 120., |_| [0.; 2]));
    deck.recall_loop(1., 2.).unwrap();
    deck.jog_loop(true, -4000).unwrap();
    deck.jog_loop(false, 4000).unwrap();
    assert_eq!(deck.loop_range(), Some((0., 24000.)));
    deck.jog_loop(true, 4000).unwrap();
    assert_eq!(deck.loop_range(), Some((23992., 24000.)));
    deck.jog_loop(true, -1000).unwrap();
    deck.jog_loop(false, -4000).unwrap();
    assert_eq!(deck.loop_range(), Some((15992., 16000.)));
}

#[test]
fn reverse_resume_from_after_out_stays_inside_audio() {
    let mut e = crate::engine::Engine::default();
    e.decks[0].load(track(8000, 120., |i| [if i >= 16000 { 1. } else { 0. }; 2]));
    e.decks[0].seek(0.9);
    e.toggle_reverse(0).unwrap();
    let d = &mut e.decks[0];
    d.enable_loop(1., 2.).unwrap();
    d.toggle();
    assert_eq!(d.position, 16000.);
    let mut out = [[0.; 2]; 65];
    e.render(&mut out, 8000);
    assert_eq!(out, [[0.; 2]; 65]);
    assert_eq!(e.decks[0].position, 15935.);
}
