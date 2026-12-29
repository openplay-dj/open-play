use super::*;
use std::{collections::HashSet, fs, path::PathBuf, thread::sleep};

// Only the eight selected files are decoded. Synthetic entries exercise visible
// previews and disk writes without generating thousands of audio files.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn wheel(index: usize) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos2(285., 824.)),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., if index % 80 < 60 { -39. } else { 39. }),
            modifiers: Default::default(),
        },
    ]
}

#[test]
#[ignore = "needs eight OPEN_PLAY_TEST_TRACKS with the first four sync-compatible"]
fn muted_library_under_load() {
    let files = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 8);
    let state =
        std::env::temp_dir().join(format!("openplay-library-mix-{}.json", std::process::id()));
    assert!(!state.exists());
    let file = Scratch(state);
    let mut app = Studio::new(4, Some(file.0.clone()), false).unwrap();
    app.import(files[..4].to_vec(), true);
    let deadline = Instant::now() + Duration::from_secs(180);
    while app.busy() || app.saving() {
        app.tick();
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(5));
    }
    assert!(app.loaded.iter().all(Option::is_some) && !app.audible);
    for i in 0..10000 {
        let row = app.library.add(PathBuf::from(format!("row-{i:05}.wav")));
        app.library.set_preview(row, &[[0.4, 0.6, 0.1]; 240], 180.);
    }
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            d.seek(0.28 + i as f64 * 0.08)
        }
    });
    let ctx = Context::default();
    view::style(&ctx);
    app.zoom = 16.;
    frame(&mut app, &ctx, vec![]);
    for (x, y) in [
        (101., 391.),
        (897., 391.),
        (101., 579.),
        (897., 579.),
        (1324., 265.),
        (521., 455.),
        (1324., 455.),
    ] {
        click(&mut app, &ctx, x, y);
    }
    assert_group(&app);
    let start = app.audio.edit(|e| e.decks.each_ref().map(|d| d.position));
    let began = Instant::now();
    app.import(files[4..].to_vec(), false);
    println!("Import entry and snapshot {:?}", began.elapsed());
    app.hotcue(0, 0, false);
    let cue = app.library.rows[0].cues[0].unwrap();
    let mut frames = vec![];
    let mut worst = (Duration::ZERO, cost::Cost::default(), None);
    let mut visible = HashSet::new();
    let mut max_residual = 0f64;
    let mut concurrent = false;
    let mut searched = false;
    while app.busy() || app.saving() {
        let n = frames.len();
        if n == 8 {
            app.search = "row-09876".into();
        }
        if n == 11 {
            app.search.clear();
        }
        concurrent |= app.busy() && app.saving();
        cost::take();
        let now = Instant::now();
        let cpu = cost::cpu_time();
        let output = frame(&mut app, &ctx, wheel(n));
        for item in &output.shapes {
            if let egui::Shape::Text(t) = &item.shape
                && t.galley.text().starts_with("row-")
            {
                searched |= (8..11).contains(&n) && t.galley.text() == "row-09876";
                visible.insert(t.galley.text().to_owned());
            }
        }
        let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
        assert!(!mesh.is_empty());
        let elapsed = now.elapsed();
        frames.push(elapsed);
        if elapsed > worst.0 {
            worst = (
                elapsed,
                cost::take(),
                cpu.zip(cost::cpu_time()).map(|(a, b)| b - a),
            );
        }
        app.audio.edit(|e| {
            assert_eq!(e.master_deck, Some(0));
            let beats = e
                .decks
                .each_ref()
                .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
            for i in 1..4 {
                let delta = beats[i] - beats[0];
                max_residual = max_residual.max((delta - delta.round()).abs());
                assert!(e.decks[i].synced);
            }
            assert!(e.decks.iter().all(|d| d.playing));
        });
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(16).saturating_sub(now.elapsed()));
    }
    let n = frames.len();
    frames.sort_unstable();
    println!(
        "{n} frames, median {:?}, p95 {:?}, worst (wall, UI buckets, CPU) {worst:?}",
        frames[n / 2],
        frames[(95 * n).div_ceil(100) - 1]
    );
    println!(
        "Max residual {max_residual} beats, {} distinct visible synthetic rows, search {searched}",
        visible.len()
    );
    assert!(concurrent && searched && visible.len() > 8 && max_residual < 0.0001);
    app.audio
        .edit(|e| assert!(e.decks.iter().zip(start).all(|(d, old)| d.position > old)));
    app.stop_all();
    assert!(app.save_error.is_none());
    let disk = library::Library::open(Some(file.0.clone())).unwrap();
    assert_eq!(disk.rows.len(), 10008);
    assert!(disk.rows.iter().all(|r| !r.overview.is_empty()));
    assert_eq!(disk.rows[0].cues[0], Some(cue));
    assert!(files.iter().all(|path| disk.index(path).is_some()));
}
