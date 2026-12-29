use super::*;
use std::{fs, sync::Arc};

#[test]
fn replacing_d_does_not_transfer_play_or_cue_to_a_different_load() {
    let path = std::env::temp_dir().join(format!("openplay-ownership-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &recovery::fixture_wav()).unwrap();
    drop(file);
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    for i in 0..3 {
        app.act(i, engine::Deck::toggle);
    }
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let source = |app: &Studio| app.audio.edit(|e| e.decks[3].track.clone().unwrap());
    let paused = |app: &Studio| app.audio.edit(|e| !e.decks[3].playing);
    let play = |app: &mut Studio, pressed| pointer(app, &ctx, 897., 579., pressed);

    // No UI frame intervenes. Even a reload of the same path must invalidate
    // a press that predates the request.
    let old = source(&app);
    play(&mut app, true);
    app.request(0, 3);
    recovery::settle(&mut app);
    play(&mut app, false);
    assert!(!Arc::ptr_eq(&old, &source(&app)) && paused(&app));

    // The first draw after request starts the decode but cannot install it.
    // Settle without UI frames to force the handoff before pointer release.
    app.request(0, 3);
    play(&mut app, true);
    assert_eq!(app.pending[3], Some(0));
    recovery::settle(&mut app);
    play(&mut app, false);
    assert!(paused(&app));

    app.request(0, 3);
    pointer(&mut app, &ctx, 833., 579., true);
    assert_eq!(app.pending[3], Some(0));
    assert!(!app.held[3] && paused(&app));
    recovery::settle(&mut app);
    pointer(&mut app, &ctx, 833., 579., false);

    // Stop remains deck-owned and can cancel a load across the same boundary.
    let before_stop = source(&app);
    pointer(&mut app, &ctx, 954., 579., true);
    app.request(0, 3);
    pointer(&mut app, &ctx, 954., 579., false);
    assert_eq!(app.pending[3], None);
    recovery::settle(&mut app);
    assert!(Arc::ptr_eq(&before_stop, &source(&app)) && paused(&app));

    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 897., 579.);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| d.playing)));
    app.stop_all();
    fs::remove_file(path).unwrap();
}
