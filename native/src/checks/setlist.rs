use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn setlist_rows_keep_each_play_distinct() {
    let dir = std::env::temp_dir().join(format!("openplay-session-ui-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let song = dir.join("club.wav");
    let file = dir.join("library.json");
    fs::write(&song, fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.import(vec![song.clone()], true);
    settle(&mut app);
    let ctx = Context::default();
    let open_menu = |app: &mut Studio| {
        let from = text_position(app, &ctx, "club");
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![
                    Event::PointerMoved(from),
                    Event::PointerButton {
                        pos: from,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    open_menu(&mut app);
    click_label(&mut app, &ctx, "Add to Prepare");
    assert_eq!(app.library.prepared(), [0]);
    click_label(&mut app, &ctx, "Prepare");
    text_position(&mut app, &ctx, "club");
    assert!(!app.library.rows[0].overview.is_empty());
    open_menu(&mut app);
    frame(&mut app, &ctx, vec![]);
    text_position(&mut app, &ctx, "Insert in History");
    click_label(&mut app, &ctx, "D");
    assert_eq!(app.library.history()[0].deck, 3);
    assert!(app.library.history()[0].manual);
    assert_eq!(app.library.prepared(), [0]);
    app.act(0, engine::Deck::toggle);
    app.act(0, engine::Deck::stop);
    assert!(app.library.prepared().is_empty());
    text_position(
        &mut app,
        &ctx,
        "Right-click a track title and choose Add to Prepare.",
    );
    click_label(&mut app, &ctx, "History");
    app.search = "club".into();
    click_label(&mut app, &ctx, "TRACK");
    assert_eq!(app.library.history().len(), 2);
    let pos = text_position(&mut app, &ctx, "Remove");
    click(&mut app, &ctx, pos.x, pos.y);
    assert_eq!(app.library.history().len(), 1);
    assert_eq!(app.library.history()[0].deck, 0);
    click_label(&mut app, &ctx, "Current ▾");
    click_label(&mut app, &ctx, "New session");
    assert!(app.library.history().is_empty());
    assert_eq!(app.library.sessions()[0].entries.len(), 1);
    drop(app);
    let mut app = Studio::new(4, Some(file), false).unwrap();
    let ctx = Context::default();
    click_label(&mut app, &ctx, "History");
    click_label(&mut app, &ctx, "Current ▾");
    frame(&mut app, &ctx, vec![]);
    let caption = frame(&mut app, &ctx, vec![])
        .shapes
        .into_iter()
        .find_map(|s| match s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("Set 1 ·") => {
                Some(t.galley.text().to_owned())
            }
            _ => None,
        })
        .expect("archived session");
    click_label(&mut app, &ctx, &caption);
    text_position(&mut app, &ctx, "club");
    assert_eq!(app.library.rows[0].path, song);
    assert!(app.loaded.iter().all(Option::is_none));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
