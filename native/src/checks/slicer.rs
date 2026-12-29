use super::*;
use std::fs;

fn hold_slice(app: &mut Studio, ctx: &Context) {
    let pos = tempo_controls::label(&frame(app, ctx, vec![]), "Slice 2");
    let hovered = frame(app, ctx, vec![Event::PointerMoved(pos)]);
    let pos = tempo_controls::label(&hovered, "Slice 2");
    pointer(app, ctx, pos.x, pos.y, true);
    assert!(app.audio.edit(|e| e.decks[3].slicing()), "{}", app.message);
}

#[test]
fn slicer_on_d_releases_to_pause_or_running_domain_and_respects_stop() {
    let path = std::env::temp_dir().join(format!("openplay-slicer-{}.wav", std::process::id()));
    std::io::Write::write_all(
        &mut fs::File::create_new(&path).unwrap(),
        &recovery::fixture_wav(),
    )
    .unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone(); 4], true);
    recovery::settle(&mut app);
    fs::remove_file(path).unwrap();
    app.change_grid(
        3,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.jump(3, 4);
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    recovery::click_label(&mut app, &ctx, "Slicer");

    hold_slice(&mut app, &ctx);
    app.audio.edit(|e| {
        e.render(&mut [[0.; 2]; 512], 8000);
        assert!(e.peaks[3] > 0.);
        assert_eq!(&e.peaks[..3], &[0.; 3]);
        assert!(!e.decks[3].playing);
        assert_eq!(e.decks[3].position, 16_000.);
    });
    pointer(&mut app, &ctx, 8., 8., false);
    app.audio.edit(|e| {
        let mut after = [[0.; 2]; 512];
        e.render(&mut after, 8000);
        assert!(!e.decks[3].rolling());
        assert_eq!(e.decks[3].position, 16_000.);
        assert!(after[256..].iter().all(|sample| *sample == [0.; 2]));
    });

    recovery::click_label(&mut app, &ctx, "Slicer Loop");
    app.act(3, engine::Deck::toggle);
    hold_slice(&mut app, &ctx);
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| app.draw(ctx),
    );
    app.audio.edit(|e| {
        let d = &e.decks[3];
        assert!(!d.rolling() && d.playing);
        assert_eq!(d.slice_domain(), Some(8));
        assert_eq!(d.loop_range(), Some((0., 32_000.)));
        assert!(e.decks[..3].iter().all(|other| !other.playing
            && !other.rolling()
            && other.loop_range().is_none()
            && other.position == 0.));
    });

    pointer(&mut app, &ctx, 8., 8., false);
    hold_slice(&mut app, &ctx);
    app.act(3, engine::Deck::stop);
    pointer(&mut app, &ctx, 8., 8., false);
    app.audio.edit(|e| {
        let d = &e.decks[3];
        assert!(!d.rolling() && !d.playing);
        assert_eq!(d.position, 0.);
        assert_eq!(d.slice_domain(), None);
        assert_eq!(d.loop_range(), None);
    });

    hold_slice(&mut app, &ctx);
    app.set_count(2);
    assert!(!app.audio.edit(|e| e.decks[3].rolling()));
    pointer(&mut app, &ctx, 8., 8., false);
    app.set_count(4);
    assert!(
        app.audio
            .edit(|e| e.decks.iter().all(|d| !d.playing && !d.rolling()))
    );
}

#[test]
fn slicer_release_after_stop_or_replacement_cannot_claim_the_new_track() {
    let dir = std::env::temp_dir().join(format!("openplay-slice-load-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let [old, new] = ["old.wav", "new.wav"].map(|name| dir.join(name));
    let mut wav = recovery::fixture_wav();
    fs::write(&old, &wav).unwrap();
    wav[44..46].copy_from_slice(&(-12000_i16).to_le_bytes());
    fs::write(&new, wav).unwrap();

    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![old.clone(); 4], true);
    recovery::settle(&mut app);
    let next = app.library.add(new.clone());
    let grid = || studio::timing::Timing {
        fixed: Some(120.),
        ..Default::default()
    };
    app.change_grid(3, grid());
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    recovery::click_label(&mut app, &ctx, "Slicer");

    // Stop wins even if the decoder has already picked up the request.
    hold_slice(&mut app, &ctx);
    app.request(next, 3);
    assert_eq!(app.pending[3], Some(next));
    assert!(!app.audio.edit(|e| e.decks[3].rolling()));
    app.tick();
    app.act(3, engine::Deck::stop);
    recovery::settle(&mut app);
    pointer(&mut app, &ctx, 8., 8., false);
    assert_eq!(app.loaded[3].as_ref(), Some(&old));
    assert!(
        app.audio
            .edit(|e| !e.decks[3].playing && !e.decks[3].rolling())
    );

    // No UI frame between the original press, the handoff and a new audition.
    app.pads = Some(3);
    hold_slice(&mut app, &ctx);
    app.request(next, 3);
    recovery::settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&new));
    assert!(
        app.audio
            .edit(|e| !e.decks[3].playing && !e.decks[3].rolling())
    );
    app.change_grid(3, grid());
    app.audio.edit(|e| e.decks[3].begin_slice(8, 2, 2)).unwrap();
    pointer(&mut app, &ctx, 8., 8., false);
    app.audio.edit(|e| {
        assert!(e.decks[3].slicing());
        assert_eq!(e.decks[3].roll_beats(), Some(0.5));
        assert!(e.decks.iter().all(|d| !d.playing && d.position == 0.));
        e.decks[3].end_roll();
    });
    fs::remove_dir_all(dir).unwrap();
}
