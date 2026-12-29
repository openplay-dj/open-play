use super::*;

// Six seconds at 150 BPM in C, then a louder 120 BPM section in F#.
// A full-track estimate and a clipped decode must both be distinguishable.
fn changing_wav() -> Vec<u8> {
    let mut wav = fixture_wav();
    let data_bytes = 30 * 8000 * 2u32;
    wav.resize(44 + data_bytes as usize, 0);
    wav[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    wav[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    for (i, sample) in wav[44..].chunks_exact_mut(2).enumerate() {
        let (period, pitches, gain) = if i < 6 * 8000 {
            (3200, [261.626, 329.628, 391.995], 1.)
        } else {
            (4000, [369.994, 466.164, 554.365], 2.)
        };
        let t = std::f64::consts::TAU * i as f64 / 8000.;
        let tone = pitches.iter().map(|hz| (t * hz).sin()).sum::<f64>();
        let click = if i % period < 40 { 11_000. } else { 0. };
        sample.copy_from_slice(&((gain * (click + 1600. * tone)) as i16).to_le_bytes());
    }
    wav
}

#[test]
fn scoped_estimates_keep_the_full_track_through_load_and_restore() {
    let (set, mut app) = Set::build("analysis-window");
    let path = set.0.join("set-a.wav");
    let wav = changing_wav();
    fs::write(&path, &wav).unwrap();
    let full = media::decode(&path).unwrap();
    assert_eq!(full.samples.len(), 30 * 8000);
    assert_ne!(full.key.as_deref(), Some("C"));
    assert!((full.grid.as_ref().unwrap().bpm - 150.).abs() > 5.);
    let level = loudness::measure(&full.samples, full.rate).unwrap();
    let digest = media::sample_digest(full.rate, &full.samples);
    app.analyze_rows(
        [0],
        Options {
            level: true,
            window_seconds: Some(6),
            ..Default::default()
        },
    );
    settle(&mut app);
    let check = |app: &Studio| {
        let row = &app.library.rows[0];
        assert!(!app.audible);
        assert_eq!(row.seconds, 30.);
        assert_eq!(row.pcm_sha256, Some(digest));
        assert!(row.matches_preview(&full.overview));
        let measured = row.level.unwrap();
        assert_eq!(measured.peak, level.peak);
        assert!((measured.lufs.unwrap() - level.lufs.unwrap()).abs() < 1e-6);
        assert_eq!(row.key.as_deref(), Some("C"), "{}", app.message);
        assert_eq!(row.key_window_seconds, Some(6));
        assert!((row.timing.fixed.unwrap() - 150.).abs() < 0.1);
        assert_eq!(row.tempo_window_seconds, Some(6));
    };
    check(&app);
    app.request(0, 3);
    settle(&mut app);
    check(&app);
    app.audio.edit(|e| e.decks[3].seek(0.75));
    drop(app);
    let mut app = set.open();
    app.restore_session();
    settle(&mut app);
    check(&app);
    app.audio.edit(|e| {
        let deck = &e.decks[3];
        let track = deck.track.as_ref().unwrap();
        assert!(!deck.playing);
        assert!((deck.position - 22.5 * 8000.).abs() < 1.);
        assert_eq!(track.samples.len(), full.samples.len());
        assert_eq!(track.samples.last(), full.samples.last());
        assert_eq!(track.key.as_deref(), Some("C"));
        let grid = deck.grid.as_ref().unwrap();
        assert!((grid.local_bpm(deck.position) - 150.).abs() < 0.1);
    });
    assert_eq!(fs::read(path).unwrap(), wav);
}

#[test]
fn import_window_and_undo_follow_the_saved_estimate() {
    let (set, mut app) = Set::build("window-import");
    let path = set.0.join("set-a.wav");
    fs::write(&path, changing_wav()).unwrap();
    for seconds in [5, 1801] {
        let options = Options {
            window_seconds: Some(seconds),
            ..Default::default()
        };
        app.analyze_rows([0], options);
        assert!(!app.analyzing());
        let mut prefs = app.library.import_analysis;
        prefs.save_fields(options);
        assert!(!prefs.valid());
    }
    app.library.import_analysis.window_seconds = Some(6);
    app.import(vec![path], false);
    settle(&mut app);
    assert_eq!(app.library.rows[0].tempo_window_seconds, Some(6));
    assert_eq!(app.library.rows[0].key_window_seconds, Some(6));
    app.analyze_rows(
        [0],
        Options {
            replace_tempo: true,
            key: false,
            window_seconds: Some(1800),
            ..Default::default()
        },
    );
    settle(&mut app);
    assert_eq!(app.library.rows[0].tempo_window_seconds, None);
    assert_eq!(app.library.rows[0].key_window_seconds, Some(6));
    app.request(0, 0);
    settle(&mut app);
    app.undo_grid(0);
    let row = &app.library.rows[0];
    assert_eq!(row.tempo_window_seconds, Some(6));
    assert!(row.previous_timing.is_none() && row.previous_tempo_window_seconds.is_none());

    app.audio.edit(|e| e.decks[0].seek(0.75));
    app.editor = Some((0, 130.));
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, label| click_label(app, &ctx, label);
    click(&mut app, "+1 ms");
    assert_eq!(app.library.rows[0].timing.shift, 0.001);
    assert_eq!(app.library.rows[0].tempo_window_seconds, Some(6));
    click(&mut app, "At playhead");
    assert!(!app.library.rows[0].timing.markers.is_empty());
    assert_eq!(app.library.rows[0].tempo_window_seconds, Some(6));
    click(&mut app, "Set fixed grid here");
    assert_eq!(app.library.rows[0].tempo_window_seconds, None);
    click(&mut app, "Undo last edit");
    assert_eq!(app.library.rows[0].tempo_window_seconds, Some(6));
    drop(app);
    let reopened = set.open();
    assert_eq!(reopened.library.rows[0].tempo_window_seconds, Some(6));
    assert!(!reopened.library.rows[0].timing.markers.is_empty());
}

#[test]
#[ignore = "requires four local reference tracks and opens no output device"]
fn limited_import_then_load_a_to_d() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    app.library.import_analysis.window_seconds = Some(60);
    app.import(files, false);
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(90);
        while app.busy() {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!app.audible && app.failed.is_empty(), "{}", app.message);
    };
    wait(&mut app);
    let saved = app.library.rows.clone();
    for d in 0..4 {
        app.request(d, d);
    }
    wait(&mut app);
    let mut keys = 0;
    for (i, row) in saved.iter().enumerate() {
        let loaded = &app.library.rows[i];
        assert!(row.seconds > 60. && row.level.is_some() && row.pcm_sha256.is_some());
        assert_eq!(row.tempo_window_seconds, Some(60));
        assert_eq!(row.key_window_seconds, row.key.as_ref().map(|_| 60));
        assert_eq!(row.timing, loaded.timing);
        if row.key.is_some() {
            keys += 1;
            assert_eq!(row.key, loaded.key);
        }
        app.audio.edit(|e| {
            let deck = &e.decks[i];
            let t = deck.track.as_ref().unwrap();
            assert!(!deck.playing && row.matches_preview(&t.overview));
            assert_eq!(
                t.samples.len(),
                (row.seconds * t.rate as f64).round() as usize
            );
            assert_eq!(deck.grid.as_ref().unwrap().bpm, row.timing.fixed.unwrap());
            assert_eq!(loaded.key, t.key);
            println!(
                "Deck {i} · {:.1}s · {:.2} BPM · partial key {} · {} frames · {} preview bins",
                row.seconds,
                row.timing.fixed.unwrap(),
                row.key.is_some(),
                t.samples.len(),
                t.overview.len()
            );
        });
    }
    assert!(keys > 0);
}
