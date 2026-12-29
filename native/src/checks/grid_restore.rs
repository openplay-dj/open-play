use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::fs;

#[test]
fn restore_ungridded_copies_releases_playing_and_armed_followers() {
    let source = std::env::temp_dir().join(format!("openplay-grid-{}.wav", std::process::id()));
    let mut silent = fixture_wav();
    silent[44..].fill(0);
    fs::write(&source, silent).unwrap();
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![source.clone(); 4], true);
    settle(&mut app);
    fs::remove_file(source).unwrap();

    app.change_grid(
        0,
        studio::timing::Timing {
            fixed: Some(120.),
            ..Default::default()
        },
    );
    let master = app.audio.edit(|e| {
        for deck in &mut e.decks {
            deck.seek(0.9);
        }
        e.decks[0].toggle();
        e.decks[1].toggle();
        for d in 1..4 {
            e.sync(d)?;
        }
        Ok::<_, String>(e.master_deck)
    });
    assert_eq!(master.unwrap(), Some(0));

    let ctx = Context::default();
    app.editor = Some((3, 120.));
    click_label(&mut app, &ctx, "Restore analysis");
    let (master, decks) = app.audio.edit(|e| {
        (
            e.master_deck,
            e.decks
                .each_ref()
                .map(|d| (d.playing, d.grid.is_some(), d.synced, d.sync_loss.is_some())),
        )
    });
    assert!(master.is_none());
    assert_eq!(
        decks,
        [
            (true, false, false, false),
            (true, false, false, true),
            (false, false, false, true),
            (false, false, false, true),
        ]
    );
    click_label(&mut app, &ctx, "Undo last edit");
    assert!(app.audio.edit(|e| {
        e.master_deck.is_none() && e.decks.iter().all(|d| d.grid.is_some() && !d.synced)
    }));
}
