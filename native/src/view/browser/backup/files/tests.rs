use super::*;
use crate::{checks::recovery, library::playlist};
use std::fs;

#[test]
fn delayed_playlist_export_keeps_original_crate_and_rejects_stale_search() {
    let dir = std::env::temp_dir().join(format!("openplay-playlist-choice-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let ctx = Context::default();
    let mut app = Studio::new(4, None, false).unwrap();
    let files = ["a.wav", "b.wav", "other.wav"].map(|name| dir.join(name));
    let [a, b, other] = files.clone().map(|file| app.library.add(file));
    let set = app.library.create_crate("Set").unwrap();
    let second = app.library.create_crate("Other").unwrap();
    app.library.append_tracks(set, vec![b, a]).unwrap();
    app.library.append_tracks(second, vec![other]).unwrap();

    let save = app.picker.defer();
    assert!(export(&mut app, &ctx, set));
    picker::poll(&mut app, &ctx);
    assert!(app.picker.pending());
    app.library.toggle_member(set, b).unwrap();
    app.library.move_crate(set, second).unwrap();
    let out = dir.join("set.m3u8");
    save.send(Some(out.clone())).unwrap();
    picker::poll(&mut app, &ctx);
    recovery::settle(&mut app);
    assert_eq!(
        playlist::read(&out).unwrap(),
        [files[1].clone(), files[0].clone()]
    );

    let cancel = app.picker.defer();
    assert!(export(&mut app, &ctx, set));
    cancel.send(None).unwrap();
    picker::poll(&mut app, &ctx);
    assert!(!app.picker.pending() && !app.busy());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

    let search = app.picker.defer();
    locate(&mut app, &ctx);
    app.library.add(dir.join("new.wav"));
    search.send(Some(dir.clone())).unwrap();
    picker::poll(&mut app, &ctx);
    assert!(!app.relocation.running());
    assert!(app.relocation.status.contains("paths changed"));
    assert!(!app.audible);
    let on_quit = dir.join("quit.m3u8");
    app.export_playlist(0, on_quit.clone()).unwrap();
    assert!(app.busy());
    drop(app);
    assert_eq!(playlist::read(&on_quit).unwrap(), [files[2].clone()]);
    fs::remove_dir_all(dir).unwrap();
}
