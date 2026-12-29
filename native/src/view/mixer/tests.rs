use super::*;

#[test]
fn filter_controls_preserve_minimum_four_deck_mixer() {
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    let ctx = Context::default();
    crate::view::style(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(970., 700.));
    let clock = std::cell::Cell::new(0.0);
    let draw = |app: &mut Studio, events| {
        clock.set(clock.get() + 1.0 / 60.);
        ctx.run(
            RawInput {
                time: Some(clock.get()),
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    let labels = |app: &mut Studio, name: &str| {
        draw(app, vec![]);
        draw(app, vec![])
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                Shape::Text(t) if t.galley.text() == name => {
                    let bounds = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(screen.contains_rect(bounds), "{name} outside the screen");
                    Some(bounds.center())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let rightmost = |app: &mut Studio, name: &str| {
        labels(app, name)
            .into_iter()
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("Missing {name}"))
    };
    let pointer = |app: &mut Studio, pos, pressed| {
        draw(
            app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    };
    let click = |app: &mut Studio, pos| {
        pointer(app, pos, true);
        pointer(app, pos, false);
    };
    let choose = |app: &mut Studio, name| {
        let pos = rightmost(app, name);
        click(app, pos);
    };
    assert!(labels(&mut app, "FILTER").is_empty());
    assert_eq!(app.snapshot().mixer.eq_boost(), 6.);
    let high = rightmost(&mut app, "HIGH") - vec2(0., 14.);
    pointer(&mut app, high, true);
    draw(&mut app, vec![Event::PointerMoved(high - vec2(0., 70.))]);
    pointer(&mut app, high - vec2(0., 70.), false);
    assert_eq!(app.snapshot().decks[3].eq, [0., 0., 6.]);
    choose(&mut app, "D  ▾");
    choose(&mut app, "Mono output");
    assert!(app.snapshot().mixer.mono);
    choose(&mut app, "+12 dB");
    assert_eq!(app.snapshot().decks[3].eq, [0., 0., 12.]);
    choose(&mut app, "+6 dB");
    assert_eq!(app.snapshot().decks[3].eq, [0., 0., 6.]);
    click(&mut app, pos2(2., 2.));
    clock.set(clock.get() + 0.6);
    draw(&mut app, vec![Event::PointerMoved(high)]);
    click(&mut app, high);
    click(&mut app, high);
    choose(&mut app, "D  ▾");
    choose(&mut app, "Channel filters");
    choose(&mut app, "Reverse");
    choose(&mut app, "Power");
    choose(&mut app, "Bypass");
    click(&mut app, pos2(2., 2.));
    assert!(app.snapshot().mixer.filters);
    assert!(app.snapshot().mixer.power);
    assert!(app.snapshot().mixer.reverse && app.snapshot().mixer.disabled);
    for name in ["HIGH", "MID", "LOW", "FILTER", "Cue", "Mute"] {
        assert_eq!(labels(&mut app, name).len(), 4, "{name}");
    }
    let dial = rightmost(&mut app, "FILTER") - vec2(0., 14.);
    pointer(&mut app, dial, true);
    draw(&mut app, vec![Event::PointerMoved(dial - vec2(0., 40.))]);
    pointer(&mut app, dial - vec2(0., 40.), false);
    let prior = app.snapshot().decks[3].filter;
    assert!(prior > 0.);
    draw(&mut app, vec![]);
    draw(
        &mut app,
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key: Key::ArrowDown,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect(),
    );
    assert!(app.snapshot().decks[3].filter < prior);
    clock.set(clock.get() + 0.6);
    draw(&mut app, vec![Event::PointerMoved(dial)]);
    click(&mut app, dial);
    click(&mut app, dial);
    let channels = app.audio.edit(|e| {
        e.decks
            .each_ref()
            .map(|d| (d.filter, d.eq, d.gain, d.headphone, d.playing))
    });
    assert_eq!(channels, [(0., [0.; 3], 0.8, false, false); 4]);
    choose(&mut app, "D  ▾");
    choose(&mut app, "Channel filters");
    click(&mut app, pos2(2., 2.));
    assert!(labels(&mut app, "FILTER").is_empty());
}
