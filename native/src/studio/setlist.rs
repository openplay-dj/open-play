use super::Studio;
use crate::engine::{Deck, Engine};

fn performing(deck: &Deck) -> bool {
    deck.playing && !deck.auditioning() && !deck.pitch_audition()
}

impl Studio {
    // Cue + Play may latch several decks together. Compare inside one edit,
    // then update the library only after the mixer is free.
    pub(super) fn edit_transport<T>(&mut self, action: impl FnOnce(&mut Engine) -> T) -> T {
        let (result, starts) = self.audio.edit(|engine| {
            let before = engine.decks.each_ref().map(performing);
            let result = action(engine);
            let starts: [bool; 4] =
                std::array::from_fn(|i| !before[i] && performing(&engine.decks[i]));
            (result, starts)
        });
        // Audio::edit pauses every deck on output failure, even after the closure.
        if !self.audio.failed() {
            for (deck, started) in starts.into_iter().enumerate() {
                if started
                    && let Some(row) = self.timing_row(deck)
                    && self.library.record_play(row, deck, false)
                {
                    if !self.library.retain_prepared {
                        self.cancel_prepared_advance(Some(row));
                    }
                    self.mark_row(row, false);
                }
            }
        }
        result
    }
}

#[test]
fn history_persists_only_committed_starts() {
    use crate::checks::recovery::{fixture_wav, settle};
    use std::fs;

    let dir = std::env::temp_dir().join(format!("openplay-starts-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("library.json");
    let a = dir.join("first.wav");
    let b = dir.join("second.wav");
    let bytes = fixture_wav();
    fs::write(&a, &bytes).unwrap();
    fs::write(&b, &bytes).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    app.act(3, Deck::toggle);
    app.import(vec![a.clone(), b.clone(), a, b], true);
    settle(&mut app);
    assert!(app.library.add_to_prepare(0));
    assert!(app.library.add_to_prepare(1));
    app.act(1, Deck::cue_down);
    app.finish_cues(false);
    app.hotcue(3, 0, false);
    assert!(app.pitch_pad(3, 0, 3, false));
    app.release_pitch(3);
    assert!(app.library.history().is_empty());
    assert_eq!(app.library.prepared(), &[0, 1]);

    app.act(0, Deck::toggle);
    assert_eq!(app.library.prepared(), &[1]);
    app.double(1);
    assert!(app.audio.edit(|e| e.decks[1].playing));
    app.edit_loop(0, |deck| deck.recall_loop(0., 2.));
    assert!(app.message.is_empty(), "{}", app.message);
    app.act(0, Deck::toggle);
    app.act(1, Deck::stop);
    assert_eq!(app.library.history().len(), 1);

    app.act(1, Deck::cue_down);
    app.finish_cues(true);
    app.finish_cues(true);
    app.hotcue(2, 0, false);
    app.hotcue(2, 0, false);
    app.hotcue(2, 0, false);
    assert_eq!(app.library.history().len(), 3);
    assert_eq!(app.library.prepared(), &[1]);
    assert!(app.pitch_pad(3, 0, 2, false));
    app.latch_pitch(3);
    app.release_pitch(3);
    assert!(app.audio.edit(|e| e.decks[3].playing));
    assert!(app.library.prepared().is_empty());
    app.stop_all();
    drop(app);

    let mut app = Studio::new(4, Some(file), false).unwrap();
    app.restore_session();
    settle(&mut app);
    assert!(app.loaded.iter().all(Option::is_some));
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    let starts: Vec<_> = app
        .library
        .history()
        .iter()
        .map(|p| (p.row, p.deck, p.manual))
        .collect();
    assert_eq!(
        starts,
        [(0, 0, false), (0, 1, false), (0, 2, false), (1, 3, false)]
    );
    assert!(app.library.prepared().is_empty());
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
