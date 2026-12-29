use super::*;
use crate::{checks::recovery::fixture_wav, engine::Deck};
use std::time::{Duration, Instant};

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    }
}

fn draw(app: &mut Studio, ctx: &Context, events: Vec<Event>) -> FullOutput {
    ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            focused: !events.contains(&Event::WindowFocused(false)),
            events,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    )
}

fn bends(app: &Studio) -> [f64; 4] {
    app.audio.edit(|e| e.decks.each_ref().map(|d| d.bend))
}

#[test]
fn jog_nudge_hold_release_and_stale_owner_on_four_decks() {
    let path = std::env::temp_dir().join(format!("openplay-jog-{}.wav", std::process::id()));
    assert!(!path.exists());
    std::fs::write(&path, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    let deadline = Instant::now() + Duration::from_secs(8);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    std::fs::remove_file(path).unwrap();
    for d in 0..4 {
        app.act(d, Deck::toggle);
    }
    let ctx = Context::default();
    crate::view::style(&ctx);
    let down = |k| key(k, true, Modifiers::NONE);
    let up = |k| key(k, false, Modifiers::NONE);
    draw(&mut app, &ctx, vec![]);
    draw(&mut app, &ctx, vec![down(Key::T), down(Key::H)]);
    assert_eq!(bends(&app), [-STEP, STEP, 0., 0.]);
    draw(
        &mut app,
        &ctx,
        vec![
            down(Key::T),
            down(Key::Y),
            key(Key::H, false, Modifiers::CTRL),
        ],
    );
    assert_eq!(bends(&app), [0.; 4]);
    draw(
        &mut app,
        &ctx,
        vec![up(Key::T), key(Key::G, true, Modifiers::COMMAND)],
    );
    assert_eq!(bends(&app), [STEP, 0., 0., 0.]);
    app.act(0, Deck::stop);
    app.act(0, Deck::toggle);
    app.deck_epoch[0] += 1;
    draw(&mut app, &ctx, vec![down(Key::Y), up(Key::G)]);
    assert_eq!(bends(&app), [0.; 4]);
    draw(&mut app, &ctx, vec![up(Key::Y), down(Key::G)]);
    assert_eq!(bends(&app), [0., -STEP, 0., 0.]);
    draw(&mut app, &ctx, vec![Event::WindowFocused(false)]);
    let result = draw(&mut app, &ctx, vec![Event::WindowFocused(true)]);
    assert_eq!(bends(&app), [0.; 4]);
    // The bottom-right nudge is D. A held pointer cannot restart after focus loss.
    let pos = result
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "›" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .max_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)))
        .unwrap();
    let mouse = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    draw(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(pos), mouse(pos, true)],
    );
    assert_eq!(bends(&app), [0., 0., 0., STEP]);
    draw(&mut app, &ctx, vec![Event::WindowFocused(false)]);
    draw(&mut app, &ctx, vec![Event::WindowFocused(true)]);
    assert_eq!(bends(&app), [0.; 4]);
    draw(&mut app, &ctx, vec![mouse(pos, false)]);
    app.pads = Some(0);
    draw(&mut app, &ctx, vec![down(Key::H)]);
    assert_eq!(bends(&app), [0.; 4]);
    app.pads = None;
    draw(&mut app, &ctx, vec![up(Key::H)]);
    draw(&mut app, &ctx, vec![]);
    let search = pos2(1160., 690.);
    draw(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(search), mouse(search, true)],
    );
    draw(&mut app, &ctx, vec![mouse(search, false)]);
    draw(&mut app, &ctx, vec![down(Key::T), Event::Text("t".into())]);
    assert_eq!(app.search, "t");
    assert_eq!(bends(&app), [0.; 4]);
    assert_eq!(
        app.audio.edit(|e| e.decks.each_ref().map(|d| d.rate)),
        [1.; 4]
    );
}

#[test]
fn shift_preference_guards_jog_and_key_lock() {
    let path = std::env::temp_dir().join(format!("openplay-shift-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(2, None, false).unwrap();
    app.import(vec![path.clone(); 2], true);
    crate::checks::recovery::settle(&mut app);
    std::fs::remove_file(path).unwrap();
    app.act(0, Deck::toggle);
    app.library.playback_shift = true;
    let ctx = Context::default();
    crate::view::style(&ctx);
    let send = |app: &mut Studio, modifiers, pressed| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
            modifiers,
            events: vec![
                key(Key::T, pressed, modifiers),
                key(Key::F10, pressed, modifiers),
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
    };
    let lock = |app: &Studio| app.audio.edit(|e| e.decks[1].key_lock);
    draw(&mut app, &ctx, vec![]);
    for mods in [Modifiers::NONE, Modifiers::SHIFT | Modifiers::CTRL] {
        send(&mut app, mods, true);
        assert_eq!(bends(&app), [0.; 4]);
        assert!(!lock(&app));
        send(&mut app, mods, false);
    }
    send(&mut app, Modifiers::SHIFT, true);
    assert_eq!(bends(&app), [-STEP, 0., 0., 0.]);
    assert!(lock(&app));
    send(&mut app, Modifiers::NONE, false);
    assert_eq!(bends(&app), [0.; 4]);
    assert!(lock(&app));
    app.stop_all();
}
