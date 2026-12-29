use super::*;
use crate::checks::recovery::{fixture_wav, settle};

#[test]
fn pointer_cue_cannot_latch_across_a_batched_focus_loss() {
    let path = std::env::temp_dir().join(format!("openplay-blur-cue-{}.wav", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    std::fs::remove_file(path).unwrap();
    let ctx = Context::default();
    style(&ctx);
    let frame = |app: &mut Studio, events| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
    };
    app.act(0, Deck::toggle);
    frame(&mut app, vec![]);
    let pos = pos2(831., 579.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, vec![Event::PointerMoved(pos), button(true)]);
    assert!(app.held[3]);
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 128], 8000));
    let space = |pressed| Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(
        &mut app,
        vec![
            Event::WindowFocused(false),
            Event::WindowFocused(true),
            space(true),
        ],
    );
    assert!(!app.held[3]);
    frame(&mut app, vec![button(false), space(false)]);
    app.audio.edit(|e| {
        assert!(e.decks[0].playing);
        assert!(!e.decks[3].playing);
        assert_eq!(e.decks[3].position, 0.);
    });
    frame(
        &mut app,
        vec![
            button(true),
            Event::WindowFocused(false),
            Event::WindowFocused(true),
        ],
    );
    assert!(!app.held[3]);
    assert!(!app.audio.edit(|e| e.decks[3].playing));
    assert_eq!(app.library.history().len(), 1);
}
