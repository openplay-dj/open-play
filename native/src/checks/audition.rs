use super::*;

#[test]
fn space_only_latches_a_live_cue_once() {
    let file = std::env::temp_dir().join(format!("openplay-cue-{}.wav", std::process::id()));
    let mut input = std::fs::File::create_new(&file).unwrap();
    std::io::Write::write_all(&mut input, &recovery::fixture_wav()).unwrap();
    drop(input);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![file.clone()], true);
    recovery::settle(&mut app);
    std::fs::remove_file(file).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let space = |app: &mut Studio, mods| {
        let events = [true, false].map(|pressed| Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: mods,
        });
        frame(app, &ctx, events.to_vec());
    };
    let cue = |app: &mut Studio, down| pointer(app, &ctx, 32., 391., down);
    let playing = |app: &Studio| app.audio.edit(|e| e.decks[0].playing);
    app.audio.edit(|e| e.decks[0].seek(0.25));
    cue(&mut app, true);
    space(&mut app, egui::Modifiers::NONE);
    assert!(!playing(&app));
    cue(&mut app, false);
    cue(&mut app, true);
    assert!(app.held[0] && playing(&app));
    space(&mut app, egui::Modifiers::CTRL);
    assert!(app.held[0]);
    space(&mut app, egui::Modifiers::NONE);
    assert!(!app.held[0] && playing(&app));
    space(&mut app, egui::Modifiers::NONE);
    cue(&mut app, false);
    assert!(playing(&app));
    click(&mut app, &ctx, 32., 391.);
    assert!(!playing(&app));
    cue(&mut app, true);
    assert!(playing(&app));
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    assert!(!app.held[0] && !playing(&app));
    app.audio.edit(|e| {
        let d = &mut e.decks[0];
        assert_eq!(d.position, 20000.);
        d.cue_down();
        e.render(&mut vec![[0.; 2]; 61000], 8000);
        assert!(!e.decks[0].playing && e.decks[0].position == 20000.);
    });
}
