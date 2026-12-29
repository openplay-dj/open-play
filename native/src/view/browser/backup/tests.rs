use super::*;

fn frame(app: &mut Studio, ctx: &Context, events: Vec<Event>) -> FullOutput {
    ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
            events,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    )
}

fn click(app: &mut Studio, ctx: &Context, label: &str) {
    frame(app, ctx, vec![]);
    let result = frame(app, ctx, vec![]);
    let pos = result
        .shapes
        .iter()
        .rev()
        .find_map(|shape| match &shape.shape {
            Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"));
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn backup_confirmation_preserves_cancel_and_applies_explicitly() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    crate::view::style(&ctx);
    let backup = std::env::temp_dir().join(format!("openplay-confirm-{}.json", std::process::id()));
    app.library.create_crate("Opening").unwrap();
    let choose = |app: &mut Studio, name: &str| {
        let selection = app.picker.defer();
        click(app, &ctx, "Library ▾");
        click(app, &ctx, name);
        assert!(app.picker.pending());
        frame(app, &ctx, vec![]);
        assert!(app.picker.pending() && app.restore_summary().is_none());
        selection.send(Some(backup.clone())).unwrap();
        frame(app, &ctx, vec![]);
        assert!(!app.picker.pending());
        crate::checks::recovery::settle(app);
    };
    choose(&mut app, "Export backup…");
    assert!(backup.is_file(), "{}", app.message);
    app.library.rename_crate(0, "Existing").unwrap();
    app.search = "original".into();
    choose(&mut app, "Restore backup…");
    assert_eq!(app.restore_summary(), Some((0, 1)));
    click(&mut app, &ctx, "Cancel");
    assert!(app.restore_summary().is_none());
    assert_eq!(app.library.crates()[0].name, "Existing");
    assert_eq!(app.search, "original");
    choose(&mut app, "Restore backup…");
    std::fs::remove_file(backup).unwrap();
    click(&mut app, &ctx, "Replace library");
    assert!(app.restore_summary().is_none());
    assert_eq!(app.library.crates()[0].name, "Opening");
    assert!(app.search.is_empty());
    assert!(!app.audible);
}

#[test]
fn title_selection_follows_track_across_sort_and_filter() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    crate::view::style(&ctx);
    let id = app.library.add("zebra.flac".into());
    app.library.add("apple.wav".into());
    let prepare = |app: &mut Studio, modifiers| {
        let events = [true, false].map(|pressed| Event::Key {
            key: Key::P,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
        frame(app, &ctx, events.into());
    };
    click(&mut app, &ctx, "zebra");
    click(&mut app, &ctx, "TRACK");
    let sorted = frame(&mut app, &ctx, vec![]);
    let marker = sorted
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Rect(r) if r.fill == BLUE.gamma_multiply(0.23) => Some(r.rect),
            _ => None,
        })
        .expect("selected track is visibly marked");
    let position = |name| {
        sorted
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap()
    };
    assert!(position("apple").y < position("zebra").y);
    assert!(marker.contains(position("zebra")));
    app.search = "apple".into();
    prepare(&mut app, Modifiers::COMMAND);
    assert!(app.library.prepared().is_empty());
    app.search.clear();
    app.library.edit_row(id).tags.title = "aardvark".into();
    app.mark_dirty();
    prepare(&mut app, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(app.library.prepared().is_empty());
    prepare(&mut app, Modifiers::COMMAND);
    assert_eq!(app.library.prepared(), &[id]);
    assert!(app.loaded.iter().all(Option::is_none));
    assert!(!app.audible);
}
