use super::*;
use std::fs;

#[test]
fn edits_and_assignments_reach_disk_during_preparation() {
    let dir = std::env::temp_dir().join(format!("openplay-busy-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("state.json");
    let source = dir.join("source.wav");
    fs::write(&source, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    app.import(vec![source.clone(); 4], true);
    recovery::settle(&mut app);
    app.tick();
    settle_writer(&mut app);
    let prior = app.library.session;
    let extra = (0..32)
        .map(|n| dir.join(format!("local-{n}.wav")))
        .collect::<Vec<_>>();
    for f in &extra {
        fs::hard_link(&source, f).unwrap();
    }
    app.import(extra.clone(), false);
    // An import snapshot is still owned by the writer. User changes must follow it.
    app.hotcue(0, 0, false);
    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            shift: 0.01,
            ..Default::default()
        },
    );
    app.request(1, 3);
    let mut saved = false;
    for _ in 0..25 {
        app.tick();
        std::thread::sleep(Duration::from_millis(8));
        let on_disk = library::Library::open(Some(state.clone())).unwrap();
        if on_disk.rows[0].cues[0] == Some(0.)
            && on_disk.rows[0].timing.shift == 0.01
            && on_disk.session != prior
            && on_disk.session == app.library.session
            && app.loaded[3].as_ref() == Some(&extra[0])
        {
            saved = true;
            break;
        }
    }
    assert!(app.busy() && app.queued() > 0);
    drop(app);
    for f in extra {
        fs::remove_file(f).unwrap();
    }
    fs::remove_file(state).unwrap();
    fs::remove_file(source).unwrap();
    fs::remove_dir(dir).unwrap();
    assert!(
        saved,
        "User edits or replacement assignment still missing on disk"
    );
}
