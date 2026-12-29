use super::*;
use egui::{Key, Modifiers, Popup};
use recovery::click_label;

fn tap(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .into()
}

#[test]
fn waveform_zoom_keys_match_buttons_and_leave_editors_alone() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let step = |app: &mut Studio, key, mods, span| {
        frame(app, &ctx, tap(key, mods));
        assert_eq!(app.zoom, span, "{key:?} with {mods:?}");
    };
    step(&mut app, Key::Equals, Modifiers::NONE, 2.);
    step(&mut app, Key::Plus, Modifiers::SHIFT, 1.);
    step(&mut app, Key::Plus, Modifiers::NONE, 1.);
    step(&mut app, Key::Minus, Modifiers::SHIFT, 2.);
    app.library.vertical_waves = true;
    for span in [4., 8., 16., 16.] {
        step(&mut app, Key::Minus, Modifiers::NONE, span);
    }
    let readout = text_position(&mut app, &ctx, "16s");
    click(&mut app, &ctx, readout.x + 34., readout.y);
    assert_eq!(app.zoom, 8.);
    for mods in [Modifiers::COMMAND, Modifiers::CTRL, Modifiers::ALT] {
        step(&mut app, Key::Equals, mods, 8.);
    }
    let mut events = tap(Key::Minus, Modifiers::NONE);
    events.push(Event::WindowFocused(false));
    frame(&mut app, &ctx, events);
    assert_eq!(app.zoom, 8.);

    click_label(&mut app, &ctx, "Library ▾");
    assert!(Popup::is_any_open(&ctx));
    step(&mut app, Key::Minus, Modifiers::NONE, 8.);
    let mut events = tap(Key::Escape, Modifiers::NONE);
    events.extend(tap(Key::Equals, Modifiers::NONE));
    frame(&mut app, &ctx, events);
    assert_eq!(app.zoom, 8.);
    assert!(!Popup::is_any_open(&ctx));

    click_label(&mut app, &ctx, "Search tracks or type:flac");
    let mut events = tap(Key::Minus, Modifiers::NONE);
    events.push(Event::Text("-".into()));
    frame(&mut app, &ctx, events);
    assert_eq!(app.search, "-");
    assert_eq!(app.zoom, 8.);
}
