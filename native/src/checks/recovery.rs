use super::*;
use std::fs;

fn settle(app: &mut Studio) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(app.save_error.is_none());
}

#[test]
fn moved_source_plays_to_end_and_restores_paused_with_cues() {
    let dir = std::env::temp_dir().join(format!("openplay-recovery-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("source.wav");
    let moved = dir.join("moved.wav");
    let library = dir.join("library.json");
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
    fs::rename(&original, &moved).unwrap();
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
    assert_eq!(positions, [80000., 0., 0., 16000.]);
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
