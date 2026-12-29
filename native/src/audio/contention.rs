use super::*;
use crate::{media::Track, studio::Studio};
use eframe::egui::*;

#[test]
fn passive_waveforms_draw_while_mixer_is_busy() {
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(app.audio.stream.is_none());
    let track = Arc::new(Track {
        samples: vec![[0.; 2]; 80000],
        rate: 8000,
        grid: None,
        tags: Default::default(),
        key: None,
        detail: Default::default(),
        overview: vec![],
    });
    app.audio.edit(|e| {
        for d in &mut e.decks {
            d.load(track.clone());
            d.playing = true;
        }
    });
    let ctx = Context::default();
    crate::view::style(&ctx);
    let draw = |app: &mut Studio, expected: &str| {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == expected)),
            "{expected}"
        );
    };
    draw(&mut app, "4 playing");
    draw(&mut app, "4 playing");
    let engine = app.audio.engine.clone();
    let status = app.audio.status.clone();
    let (ready, locked) = std::sync::mpsc::channel();
    let (painted, release) = std::sync::mpsc::channel();
    let mixer = thread::spawn(move || {
        let _guard = engine.lock().unwrap();
        status.peak.store(1.25_f32.to_bits(), Relaxed);
        ready.send(()).unwrap();
        release.recv_timeout(Duration::from_millis(500)).is_ok()
    });
    locked.recv().unwrap();
    draw(&mut app, "4 playing");
    let _ = painted.send(());
    assert!(mixer.join().unwrap(), "redraw waited for the mixer");
    assert_eq!(app.audio.status.peak.load(Relaxed), 1.25_f32.to_bits());
    draw(&mut app, "4 playing");
    assert_eq!(app.audio.status.peak.load(Relaxed), 0);
    app.stop_all();
    draw(&mut app, "0 playing");
}
