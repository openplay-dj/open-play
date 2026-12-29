use super::*;
use std::fs;

pub(crate) fn fixture_wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + 160_000u32).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(16000u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(160_000u32.to_le_bytes());
    for i in 0..80_000 {
        bytes.extend(if i % 4000 < 40 { 12000i16 } else { 50i16 }.to_le_bytes());
    }
    bytes
}

pub(crate) fn settle(app: &mut Studio) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(app.save_error.is_none());
}

pub(super) fn click_label(app: &mut Studio, ctx: &Context, label: &str) {
    frame(app, ctx, vec![]);
    let output = frame(app, ctx, vec![]);
    let pos = output
        .shapes
        .iter()
        .rev()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("No {label} button"));
    click(app, ctx, pos.x, pos.y);
}

#[test]
fn moved_source_plays_to_end_and_restores_paused_with_cues() {
    let dir = std::env::temp_dir().join(format!("openplay-recovery-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("source.wav");
    let moved = dir.join("moved.wav");
    let library = dir.join("library.json");
    let bytes = fixture_wav();
    fs::write(&original, &bytes).unwrap();
    let mut app = Studio::new(4, Some(library.clone()), false).unwrap();
    app.import(vec![original.clone(); 4], true);
    settle(&mut app);
    assert_eq!(app.library.rows.len(), 1);
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    app.jump(3, 4);
    app.hotcue(3, 0, false);
    assert_eq!(app.library.rows[0].cues[0], Some(2.));
    let ctx = Context::default();
    app.pads = Some(3);
    click_label(&mut app, &ctx, "In");
    app.audio.edit(|e| e.decks[3].seek(0.4));
    click_label(&mut app, &ctx, "Out");
    click_label(&mut app, &ctx, "L8");
    assert_eq!(app.library.rows[0].loops[7], Some([2., 4.]));
    click_label(&mut app, &ctx, "Exit loop");
    assert!(app.audio.edit(|e| e.decks[3].loop_range().is_none()));
    app.pads = None;
    app.editor = Some((3, 125.));
    click_label(&mut app, &ctx, "Add warp marker");
    assert_eq!(app.library.rows[0].timing.markers.len(), 1);
    click_label(&mut app, &ctx, "Undo last edit");
    assert!(app.library.rows[0].timing.markers.is_empty());
    click_label(&mut app, &ctx, "Add warp marker");
    // Paused Out and Exit leave D at four seconds. The warp starts there.
    assert_eq!(app.library.rows[0].timing.markers[0].seconds, 4.);
    assert!(app.audio.edit(|e| {
        e.decks.iter().all(|d| {
            let grid = d.grid.as_ref().unwrap();
            (grid.local_bpm(20000.) - 120.).abs() < 1e-6
                && (grid.local_bpm(36000.) - 125.).abs() < 1e-6
        })
    }));
    fs::rename(&original, &moved).unwrap();
    let wrong = dir.join("different.wav");
    let mut silent = bytes.clone();
    silent[44..].fill(0);
    fs::write(&wrong, silent).unwrap();
    app.relink(0, wrong.clone());
    settle(&mut app);
    assert!(app.message.contains("Different audio"), "{}", app.message);
    assert_eq!(app.library.rows[0].path, original);
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&original)));
    fs::remove_file(wrong).unwrap();
    let (peak, stopped) = app.audio.edit(|e| {
        e.decks[0].toggle();
        e.render(&mut vec![[0.; 2]; 80_001], 8000);
        (e.master_peak, !e.decks[0].playing)
    });
    assert!(stopped && peak > 0.);
    app.relink(0, moved.clone());
    settle(&mut app);
    assert_eq!(app.library.rows[0].path, moved);
    drop(app);
    let mut app = Studio::new(2, Some(library.clone()), false).unwrap();
    assert!(app.loaded.iter().all(Option::is_none));
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 460., 22.);
    settle(&mut app);
    assert_eq!(app.count, 4);
    assert!(app.loaded.iter().all(|p| p.as_ref() == Some(&moved)));
    let (playing, positions) = app.audio.edit(|e| {
        (
            e.decks.iter().any(|d| d.playing),
            e.decks.each_ref().map(|d| d.position),
        )
    });
    assert!(!playing);
    assert_eq!(positions, [80000., 0., 0., 32000.]);
    assert_eq!(app.library.rows[0].timing.markers.len(), 1);
    app.pads = Some(2);
    click_label(&mut app, &ctx, "L8");
    assert!(
        app.audio
            .edit(|e| !e.decks[2].playing && e.decks[2].loop_range() == Some((16000., 32000.)))
    );
    app.request(0, 2);
    app.saved_loop(2, 7, true);
    assert!(app.library.rows[0].loops[7].is_some());
    settle(&mut app);
    app.saved_loop(2, 7, true);
    assert!(app.library.rows[0].loops[7].is_none());
    app.hotcue(1, 0, false);
    assert!(
        app.audio
            .edit(|e| e.decks[1].playing && e.decks[1].position >= 16000.)
    );
    app.unload(1);
    assert!(app.loaded[1].is_some());
    app.stop_all();
    app.unload(1);
    assert!(app.loaded[1].is_none());
    drop(app);
    assert_eq!(fs::read(&moved).unwrap(), bytes);
    fs::remove_file(moved).unwrap();
    fs::remove_file(library).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn failed_snapshot_retry_includes_newer_edits() {
    let state = std::env::temp_dir().join(format!("openplay-retry-{}.json", std::process::id()));
    assert!(!state.exists());
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    app.library.create_crate("Original").unwrap();
    // Exercise a real save failure without changing permissions or the user's library.
    fs::create_dir(&state).unwrap();
    app.mark_dirty();
    app.save();
    app.library.rename_crate(0, "Revised").unwrap();
    app.mark_dirty();
    settle_writer(&mut app);
    assert!(app.save_error.is_some());
    assert!(state.is_dir());
    fs::remove_dir(&state).unwrap();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, 458., 642.);
    settle_writer(&mut app);
    assert!(app.save_error.is_none());

    let saved = library::Library::open(Some(state.clone())).unwrap();
    assert_eq!(saved.crates()[0].name, "Revised");
    drop(app);
    fs::remove_file(state).unwrap();
}

#[test]
fn minimum_size_mixer_mute_and_channel_menu() {
    let mut app = Studio::new(4, None, false).unwrap();
    let ctx = Context::default();
    view::style(&ctx);
    let mut at = |x, y, press: Option<bool>| {
        let pos = pos2(x, y);
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = press {
            events.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    at(513., 244., None);
    for y in [244., 217.] {
        at(513., y, Some(true));
        at(513., y, Some(false));
    }
    let popup = at(513., 217., None);
    assert_eq!(
        app.audio.edit(|e| e.decks.each_ref().map(|d| d.muted)),
        [false, true, false, false]
    );
    let right = popup
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == "Thru" => {
                Some(t.pos.x + t.galley.rect.width())
            }
            _ => None,
        })
        .expect("B routing popover");
    assert!(right < 970.);
}

#[test]
fn offline_deck_keeps_its_place_without_freezing_shared_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-partial-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("session.json");
    let local = dir.join("local.wav");
    let external = dir.join("external.wav");
    let offline = dir.join("offline.wav");
    fs::write(&local, fixture_wav()).unwrap();
    fs::write(&external, fixture_wav()).unwrap();
    {
        let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
        app.import(
            vec![local.clone(), local.clone(), local, external.clone()],
            true,
        );
        settle(&mut app);
        app.audio.edit(|e| e.decks[3].seek(0.35));
    }
    fs::rename(&external, &offline).unwrap();
    {
        let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
        app.restore_session();
        settle(&mut app);
        assert_eq!(app.missing_assignment(3), Some(1));
        app.audio.edit(|e| {
            e.decks[0].seek(0.25);
            e.decks[1].seek(0.50);
            e.decks[2].seek(0.75);
        });
    }
    fs::rename(&offline, &external).unwrap();
    let mut resumed = Studio::new(2, Some(state), false).unwrap();
    resumed.restore_session();
    settle(&mut resumed);
    let restored = resumed
        .audio
        .edit(|e| e.decks.each_ref().map(|d| (d.position, d.playing)));
    drop(resumed);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        restored,
        [20000., 40000., 60000., 28000.].map(|p| (p, false))
    );
}

mod checkpoint;
mod loop_resume;
mod quit;
