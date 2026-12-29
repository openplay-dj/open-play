use super::*;
use crate::library::ScratchSlot;
use std::fs;

#[test]
fn scratch_bank_midi_loads_empty_decks_and_snapshots_separate_pad_settings() {
    let dir = std::env::temp_dir().join(format!("openplay-midi-banks-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let [old, shared] = ["old.wav", "shared.wav"].map(|file| dir.join(file));
    for path in [&old, &shared] {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.cue_output);
    app.import(vec![old.clone()], true);
    app.import(vec![shared.clone()], false);
    recovery::settle(&mut app);
    app.audio.edit(|e| e.decks[0].seek(0.35));
    app.library.play_from_first_cue = true;
    app.library.edit_row(0).cues[0] = Some(1.);
    app.library.edit_row(1).cues[0] = Some(2.);
    app.library.edit_row(1).cues[7] = Some(6.);
    app.scratch_bank = 3;
    let slot = ScratchSlot {
        row: Some(1),
        cue: Some(7),
        repeat: true,
        key_lock: false,
    };
    app.set_scratch_slot(7, slot);
    app.set_scratch_slot(
        0,
        ScratchSlot {
            row: Some(1),
            cue: None,
            repeat: false,
            key_lock: true,
        },
    );
    let (input, mut send) = simulated(Mapping::HerculesMixer);
    app.midi.select(Some(input));
    let mut tap = |channel: u8, note: u8| {
        assert!(send(&[0x90 | channel, note, 127]));
        assert!(send(&[0x80 | channel, note, 0]));
    };
    tap(6, 0x77);
    tap(7, 0x70);
    tap(2, 7); // No playback from a queued press behind a bank load.
    app.poll_midi();
    assert_eq!(app.pending, [Some(1), Some(1), None, None]);
    app.tick();
    app.set_scratch_slot(
        7,
        ScratchSlot {
            cue: Some(0),
            repeat: false,
            ..slot
        },
    );
    app.scratch_bank = 0;
    recovery::settle(&mut app);
    let state = |app: &Studio| {
        app.audio.edit(|e| {
            e.decks
                .each_ref()
                .map(|d| (d.playing, d.position, d.repeat, d.key_lock))
        })
    };
    let after = state(&app);
    assert_eq!(after[0], (false, 48000., true, false));
    assert_eq!(after[1], (false, 0., false, true));
    assert!(app.loaded[..2].iter().all(|p| p.as_ref() == Some(&shared)));
    assert!(app.loaded[2..].iter().all(Option::is_none));
    tap(6, 0x7f);
    app.poll_midi();
    assert!(app.pending[0].is_none()); // An empty slot cannot recall an unrelated track.
    app.scratch_bank = 3;
    tap(6, 0x7f);
    app.poll_midi();
    recovery::settle(&mut app);
    assert_eq!(app.loaded[0], Some(old.clone()));
    assert_eq!(state(&app)[0].1, 28000.);
    assert_eq!(state(&app)[1], after[1]);
    for mapping in [Mapping::Hercules, Mapping::HerculesTransport] {
        let (_, mut packet) = simulated(mapping);
        assert!(!packet(&[0x96, 0x77, 127]));
    }
    fs::remove_file(old).unwrap();
    fs::remove_file(shared).unwrap();
    fs::remove_dir(dir).unwrap();
}
