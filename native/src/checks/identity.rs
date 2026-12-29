use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn reused_path_cannot_inherit_cues_and_relink_retries_only_missing_deck() {
    let dir = std::env::temp_dir().join(format!("openplay-identity-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("external.wav");
    let moved = dir.join("moved.wav");
    let other = dir.join("internal.wav");
    let library = dir.join("library.json");
    let mut bytes = fixture_wav();
    fs::write(&original, &bytes).unwrap();
    fs::write(&other, &bytes).unwrap();
    {
        let mut app = Studio::new(4, Some(library.clone()), false).unwrap();
        app.import(
            vec![other.clone(), other.clone(), other, original.clone()],
            true,
        );
        settle(&mut app);
        app.audio.edit(|e| e.decks[3].seek(0.35));
        app.hotcue(3, 0, false);
    }

    fs::rename(&original, &moved).unwrap();
    // Same duration and same compact preview. Only one PCM sample changed.
    bytes[44 + 128] ^= 1;
    fs::write(&original, &bytes).unwrap();
    let mut app = Studio::new(2, Some(library.clone()), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert!(app.loaded[3].is_none(), "wrong recording loaded on D");
    assert!(app.failed.contains(&1));
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    app.request(1, 3);
    settle(&mut app);
    assert_eq!(app.missing_assignment(3), Some(1));
    app.request(1, 0);
    settle(&mut app);
    assert_eq!(app.loaded[0].as_ref(), Some(&app.library.rows[0].path));
    app.act(0, engine::Deck::toggle);
    app.relink(1, moved.clone());
    settle(&mut app);
    assert!(app.loaded[3].is_none());
    click_label(&mut app, &Context::default(), "Retry D");
    settle(&mut app);
    assert_eq!(app.loaded[3].as_ref(), Some(&moved));
    app.audio.edit(|e| {
        assert!(e.decks[0].playing);
        assert!(!e.decks[3].playing);
        assert_eq!(e.decks[3].position, 28000.);
    });
    app.import(vec![original.clone()], false);
    settle(&mut app);
    assert_eq!(app.library.rows.len(), 3);

    assert_eq!(app.library.rows[2].cues[0], None);
    assert_eq!(app.library.rows[1].cues[0], Some(3.5));
    drop(app);
    let saved = library::Library::open(Some(library)).unwrap();
    assert!(saved.rows[1].overview == saved.rows[2].overview);
    assert_ne!(saved.rows[1].pcm_sha256, saved.rows[2].pcm_sha256);
    assert_eq!(fs::read(original).unwrap(), bytes);
    assert_eq!(fs::read(moved).unwrap(), fixture_wav());
    fs::remove_dir_all(dir).unwrap();
}
