use crate::{engine::Engine, media};
use std::sync::Arc;

// Both engines share the decoded songs. Only the first gets the pad events.
// Compare after the 1 ms exit ramp and check every hidden clock even on muted decks.
fn compare(held: &mut Engine, plain: &mut Engine, frames: usize) -> f32 {
    let mut a = vec![[0.; 2]; frames];
    let mut b = vec![[0.; 2]; frames];
    held.render(&mut a, 48_000);
    plain.render(&mut b, 48_000);
    for engine in [&*held, &*plain] {
        assert_eq!(engine.master_deck, Some(0));
        assert!(engine.decks[1..].iter().all(|d| d.synced));
        assert!(
            engine.master_peak < 1.,
            "limiting would affect the comparison"
        );
    }
    for (x, y) in held.decks.iter().zip(&plain.decks) {
        assert!(x.playing && y.playing && x.key_lock && y.key_lock);
        assert_eq!(x.position, y.position);
        assert_eq!(x.rate, y.rate);
    }
    assert!(a.iter().chain(&b).flatten().all(|v| v.is_finite()));
    a[64..]
        .iter()
        .flatten()
        .zip(b[64..].iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0., f32::max)
}

#[test]
#[ignore = "four local MP3s with detected grids, renders only to memory"]
fn key_locked_roll_and_slicer_rejoin_four_tracks() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 4);
    let mut held = Engine::default();
    let mut plain = Engine::default();
    for (i, path) in files.iter().enumerate() {
        let track = Arc::new(media::decode(path).unwrap());
        for engine in [&mut held, &mut plain] {
            let deck = &mut engine.decks[i];
            deck.load(Arc::clone(&track));
            deck.seek(0.3);
            deck.set_pitch(true, 0).unwrap();
            deck.toggle();
        }
    }
    for engine in [&mut held, &mut plain] {
        engine.master = 0.15;
        engine.select_master(0).unwrap();
        for d in 1..4 {
            engine.sync(d).unwrap();
        }
    }
    for (i, name) in ["A", "B", "C", "D"].into_iter().enumerate() {
        // Isolate each channel in turn so another deck cannot mask a silent pad.
        for engine in [&mut held, &mut plain] {
            for (j, deck) in engine.decks.iter_mut().enumerate() {
                deck.muted = i != j;
            }
        }
        assert_eq!(compare(&mut held, &mut plain, 2048), 0.);
        for slice in [false, true] {
            if slice {
                held.decks[i].begin_slice(8, 8, 5).unwrap();
            } else {
                held.decks[i].begin_roll(0.125).unwrap();
            }
            let mut delta = 0_f32;
            for speed in [0.94, 1.08] {
                for engine in [&mut held, &mut plain] {
                    engine.set_rate(0, speed).unwrap();
                }
                let diff = compare(&mut held, &mut plain, 16_384);
                assert!(held.decks[i].rolling() && held.decks[i].slicing() == slice);
                assert!(held.peaks[i] > 0. && diff > 1e-6, "inactive pad on {name}");
                delta = delta.max(diff);
            }
            held.decks[i].end_roll();
            let residual = compare(&mut held, &mut plain, 4096);
            let mode = if slice { "Slicer" } else { "Roll" };
            println!(
                "{name} {mode} · held peak difference {delta:.6} · release residual {residual}"
            );
            assert_eq!(residual, 0.);
        }
    }
}
