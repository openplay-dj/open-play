use super::*;
use crate::{checks::recovery, engine::Deck, view};
use eframe::egui::{RawInput, Rect, Shape, pos2, vec2};
use std::{fs, future, sync::mpsc};

#[test]
fn four_deck_pending_picker_keeps_painting_and_imports_once() {
    let dir = std::env::temp_dir().join(format!("openplay-picker-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let first = dir.join("first.wav");
    let next = dir.join("next.wav");
    for path in [&first, &next] {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![first; 4], true);
    recovery::settle(&mut app);
    for d in 0..4 {
        app.act(d, Deck::toggle);
    }
    let epochs = app.deck_epoch;
    let ctx = Context::default();
    view::style(&ctx);
    let paint = |app: &mut Studio| {
        let frame = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1360., 900.))),
                focused: true,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        assert!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "+ Import"))
        );
    };
    let (send, receive) = mpsc::channel();
    launch(
        &mut app,
        &ctx,
        future::poll_fn(move |_| receive.try_recv().map_or(Poll::Pending, Poll::Ready)),
    );
    launch(&mut app, &ctx, future::ready(None));
    for _ in 0..3 {
        paint(&mut app);
        assert!(app.picker.pending());
        assert!(app.restore_blocker().unwrap().contains("choosing files"));
        assert_eq!(app.library.rows.len(), 1);
    }
    send.send(Some(Selection::Files(vec![next.clone()])))
        .unwrap();
    paint(&mut app);
    assert!(!app.picker.pending());
    recovery::settle(&mut app);
    launch(&mut app, &ctx, future::ready(None));
    paint(&mut app);
    assert!(!app.picker.pending());
    let path = app.picker.defer();
    relink(&mut app, &ctx, 0);
    app.library
        .move_reference(0, dir.join("moved.wav"))
        .unwrap();
    path.send(Some(next.clone())).unwrap();
    paint(&mut app);
    assert!(app.message.contains("track moved"));
    assert!(!app.busy());
    assert_eq!(app.library.index(&next), Some(1));
    assert_eq!(app.library.rows.len(), 2);
    assert!(app.library.rows.iter().all(|row| !row.overview.is_empty()));
    assert_eq!(app.deck_epoch, epochs);
    assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|deck| deck.playing)));
    app.stop_all();
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
