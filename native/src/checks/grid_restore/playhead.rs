use super::*;
use studio::timing::Timing;

#[test]
fn playhead_marker_keeps_existing_sections_on_all_four_decks() {
    let source = std::env::temp_dir().join(format!("openplay-warp-{}.wav", std::process::id()));
    fs::write(&source, fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(source).unwrap();

    let original = Timing {
        fixed: Some(120.),
        shift: 0.01,
        ..Default::default()
    }
    .with_marker(9., 90.)
    .unwrap();
    app.change_grid(0, original.clone());
    app.audio.edit(|e| e.decks[3].seek(0.818));
    let ctx = Context::default();
    view::style(&ctx);
    app.editor = Some((3, 150.));
    click_label(&mut app, &ctx, "Add warp marker");
    assert_eq!(app.library.rows[0].timing.markers[0].seconds, 8.);
    click_label(&mut app, &ctx, "Undo last edit");
    click_label(&mut app, &ctx, "At playhead");
    assert!(!app.audible);
    app.audio.edit(|e| {
        for deck in &e.decks {
            let grid = deck.grid.as_ref().unwrap();
            let at = 8.18 * 8000.;
            for (frame, bpm) in [(at - 1., 120.), (at + 1., 150.), (9.1 * 8000., 90.)] {
                assert!((grid.local_bpm(frame) - bpm).abs() < 1e-6);
            }
        }
    });
    click_label(&mut app, &ctx, "Undo last edit");
    assert_eq!(app.library.rows[0].timing, original);
}
