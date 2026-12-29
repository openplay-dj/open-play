use super::*;
use std::fs;

struct Fixture(std::path::PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup(name: &str) -> (Studio, impl FnMut(&mut Studio, &[[u8; 3]]), Fixture) {
    let path = std::env::temp_dir().join(format!("openplay-jog-{name}-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Fixture(path);
    let mut app = Studio::new(4, None, false).unwrap();
    let wav = recovery::fixture_wav();
    let paths = (0..4)
        .map(|d| {
            let path = dir.0.join(format!("{d}.wav"));
            fs::write(&path, &wav).unwrap();
            path
        })
        .collect();
    app.import(paths, true);
    recovery::settle(&mut app);
    assert!(!app.audible && !app.cue_output && app.loaded.iter().all(Option::is_some));
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    let inject = move |app: &mut Studio, packets: &[[u8; 3]]| {
        for bytes in packets {
            assert!(send(bytes), "{bytes:?}");
        }
        app.poll_midi();
    };
    (app, inject, dir)
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-7, "{got} vs {want}");
}

#[test]
fn midi_jog_steps_bend_and_idle_without_ui() {
    let (mut app, mut inject, _dir) = setup("bend");
    // +5 then -2 ticks at ten milliseconds per tick on the paused deck.
    inject(&mut app, &[[0xb1, 9, 5], [0xb1, 10, 126]]);
    app.audio.edit(|e| {
        close(e.decks[0].position, 240.);
        assert!(!e.decks[0].playing);
    });
    for d in 0..4 {
        app.act(d, engine::Deck::toggle);
    }
    inject(&mut app, &[[0xb1, 9, 127], [0xb5, 10, 16]]);
    app.audio.edit(|e| {
        close(e.decks[0].bend, -0.008);
        close(e.decks[1].bend, 0.08);
        e.render(&mut [[0.; 2]; 256], 8000);
        close(e.decks[0].position, 240. + 256. * 0.992);
        close(e.decks[1].position, 256. * 1.08);
        for d in &e.decks[2..] {
            close(d.position, 256.);
        }
        // The audio clock must restore nominal speed without an egui repaint.
        e.render(&mut [[0.; 2]; 1600], 8000);
        assert!(
            e.decks
                .iter()
                .all(|d| d.playing && d.bend == 0. && d.rate == 1.)
        );
        let before = e.decks.each_ref().map(|d| d.position);
        e.render(&mut [[0.; 2]; 128], 8000);
        for (deck, at) in e.decks.iter().zip(before) {
            close(deck.position - at, 128.);
        }
    });
    app.stop_all();
}

#[test]
fn midi_jog_release_uses_angle_and_shifted_touch_is_faster() {
    let (mut app, mut inject, _dir) = setup("angle");
    let ctx = Context::default();
    view::style(&ctx);
    app.library.platter_speed = studio::PlatterSpeed::Rpm33;
    app.act(0, engine::Deck::toggle);
    inject(&mut app, &[[0x91, 8, 127], [0xb1, 10, 31]]);
    let target = 8000. * 60. / 33. * 31. / 248.;
    app.audio.edit(|e| {
        let deck = &e.decks[0];
        assert!(deck.scratching());
        close(deck.display_position(), target);
        e.render(&mut [[0.; 2]; 64], 8000);
        assert!(e.decks[0].display_position() > target);
    });
    inject(&mut app, &[[0x81, 8, 42]]);
    frame(&mut app, &ctx, vec![]);
    app.audio.edit(|e| {
        assert!(!e.decks[0].scratching() && e.decks[0].playing);
        close(e.decks[0].position, target);
    });
    app.library.platter_speed = studio::PlatterSpeed::Rpm45;
    inject(&mut app, &[[0x95, 8, 127], [0xb5, 10, 31], [0x95, 8, 0]]);
    app.audio.edit(|e| {
        let deck = &e.decks[1];
        assert!(!deck.playing && !deck.scratching());
        close(deck.position, 8000. * 60. / 45. * 31. * 4. / 248.);
    });
    app.stop_all();
}

#[test]
fn midi_jog_held_surface_cannot_move_replacement_or_survive_disconnect() {
    let (mut app, mut inject, _dir) = setup("owner");
    inject(&mut app, &[[0x91, 8, 127], [0xb1, 10, 12]]);
    assert!(app.audio.edit(|e| e.decks[0].scratching()));
    app.stop_all();
    app.request(2, 0);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0], app.loaded[2]);
    inject(&mut app, &[[0xb1, 10, 12], [0x91, 8, 0]]);
    app.audio.edit(|e| {
        assert!(!e.decks[0].scratching() && !e.decks[0].playing);
        close(e.decks[0].position, 0.);
    });
    app.act(1, engine::Deck::toggle);
    // Vinyl off on B leaves surface motion in bend mode while A scratches.
    inject(
        &mut app,
        &[
            [0x95, 1, 127],
            [0x95, 1, 0],
            [0x92, 8, 127],
            [0xb2, 10, 1],
            [0x91, 8, 127],
            [0xb1, 10, 12],
        ],
    );
    app.audio.edit(|e| {
        assert!(e.decks[0].scratching() && !e.decks[1].scratching());
        close(e.decks[1].bend, 0.008);
    });
    app.disconnect_midi();
    app.audio.edit(|e| {
        assert!(e.decks.iter().all(|d| !d.scratching() && d.bend == 0.));
        assert_eq!(
            e.decks.each_ref().map(|d| d.playing),
            [false, true, false, false]
        );
    });
    app.stop_all();
}
