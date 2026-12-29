use super::*;
use std::fs;

struct Folder(std::path::PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn midi_browse_filtered_order_prepare_and_guarded_load() {
    let dir = Folder(std::env::temp_dir().join(format!("openplay-browse-{}", std::process::id())));
    fs::create_dir(&dir.0).unwrap();
    let paths = ["mix-zulu", "skip", "mix-alpha"].map(|s| dir.0.join(format!("{s}.wav")));
    for file in &paths {
        fs::write(file, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(paths.to_vec(), false);
    recovery::settle(&mut app);
    let ctx = Context::default();
    view::style(&ctx);
    app.search = "mix".into();
    let row = app.library.index(&paths[0]).unwrap();
    let crate_id = app.library.create_crate("Set").unwrap();
    let skipped = app.library.index(&paths[1]).unwrap();
    app.library.append_tracks(crate_id, vec![skipped]).unwrap();
    for label in ["TRACK", "mix-alpha"] {
        let p = text_position(&mut app, &ctx, label);
        click(&mut app, &ctx, p.x, p.y);
    }
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    let mut packet = |app: &mut Studio, packets: &[[u8; 3]]| {
        for bytes in packets {
            assert!(send(bytes), "{bytes:?}");
            if bytes[0] >> 4 == 9 {
                assert!(send(&[bytes[0], bytes[1], 0]));
            }
        }
        frame(app, &ctx, vec![]);
        recovery::settle(app);
    };
    let load_a = [0x91, 13, 127];
    let load_b = [0x92, 13, 127];
    packet(&mut app, &[[0xb0, 1, 1], [0x90, 3, 127]]);
    assert_eq!(app.library.prepared(), &[row]);
    packet(&mut app, &[load_b]);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    app.act(1, engine::Deck::toggle);
    assert!(app.library.prepared().is_empty());
    packet(&mut app, &[[0xb3, 1, 127], load_b]);
    assert!(app.audio.edit(|e| e.decks[1].playing));
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    packet(&mut app, &[load_a]);
    assert_eq!(app.loaded[0].as_ref(), Some(&paths[2]));
    app.stop_all();
    packet(&mut app, &[[0xb0, 1, 1], load_a, [0x91, 7, 127]]);
    assert_eq!(app.loaded[0].as_ref(), Some(&paths[0]));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert_eq!(app.library.history().len(), 1);
    packet(&mut app, &[[0x90, 3, 127]]);
    assert_eq!(app.library.prepared(), &[row]);
    app.search = "skip".into();
    packet(&mut app, &[load_a]);
    assert_eq!(app.loaded[0].as_ref(), Some(&paths[0]));
    let focus = [0x90, 0, 127];
    let next = [0xb0, 1, 1];
    let previous = [0xb0, 1, 127];
    app.search = "mix".into();
    packet(&mut app, &[focus, previous]); // Already at All tracks.
    assert_eq!(app.search, "mix");
    packet(&mut app, &[next, focus, next, load_b]);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[1]));
    assert!(app.search.is_empty());

    app.search = "skip".into();
    packet(&mut app, &[focus, next]); // Already at the last crate.
    assert_eq!(app.search, "skip");
    // All tracks keeps its global ascending title sort. Rewind to mix-alpha.
    packet(&mut app, &[previous, focus, [0xb3, 1, 127], load_b]);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[2]));
    assert!(app.search.is_empty());

    app.search = "mix".into();
    packet(&mut app, &[[0x93, 3, 127]]);
    assert_eq!(app.search, "mix");
    packet(&mut app, &[next, load_b]);
    assert_eq!(app.loaded[1].as_ref(), Some(&paths[0]));
    assert!(app.library.rows.iter().all(|row| !row.overview.is_empty()));
    assert!(!app.audible);
}

#[test]
fn midi_browse_favorites_include_folded_children_once_and_load() {
    let dir = Folder(
        std::env::temp_dir().join(format!("openplay-browse-favorite-{}", std::process::id())),
    );
    fs::create_dir(&dir.0).unwrap();
    let path = dir.0.join("favorite.wav");
    fs::write(&path, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![path.clone()], false);
    recovery::settle(&mut app);
    let lib = &mut app.library;
    let parent = lib.create_crate("Set").unwrap();
    let hidden = lib.create_crate("Opener").unwrap();
    let visible = lib.create_crate("Pinned").unwrap();
    lib.create_crate("Closer").unwrap();
    lib.set_parent(hidden, Some(parent)).unwrap();
    lib.toggle_fold(parent).unwrap();
    lib.toggle_subcrates(parent).unwrap();
    lib.toggle_crate_favorite(hidden).unwrap();
    lib.toggle_crate_favorite(visible).unwrap();
    lib.append_tracks(hidden, vec![lib.index(&path).unwrap()])
        .unwrap();

    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    let mut packet = |app: &mut Studio, packets: &[[u8; 3]]| {
        for bytes in packets {
            assert!(send(bytes));
            if bytes[0] >> 4 == 9 {
                assert!(send(&[bytes[0], bytes[1], 0]));
            }
        }
        frame(app, &ctx, vec![]);
        recovery::settle(app);
    };
    let focus = [0x90, 0, 127];
    let next = [0xb0, 1, 1];
    let load_b = [0x92, 13, 127];
    packet(&mut app, &[focus, next, focus, next, load_b]);
    assert_eq!(app.loaded[1].as_ref(), Some(&path));
    assert!(app.library.crates()[parent].collapsed);
    packet(&mut app, &[focus]);
    for name in ["Pinned", "Set", "Closer"] {
        packet(&mut app, &[next]);
        assert_eq!(app.message, format!("Browse crates · {name}"));
    }
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    assert!(!app.audible);
}
