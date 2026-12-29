use super::*;
use crate::{
    audio::{Audio, routing::Driver},
    media::Track,
    recording::{Source, Status},
};
use std::sync::Arc;

fn desk() -> Device {
    Device {
        name: "Desk".into(),
        rate: 48000,
        stereo: true,
        cue: true,
    }
}

#[test]
fn output_picker_minimum_size_opt_in_recovery_and_mute() {
    let mut app = Studio::new(4, None, false).unwrap();
    app.outputs = Driver {
        discover: || Ok(vec![desk()]),
        open: Audio::simulated,
    };
    let ctx = Context::default();
    style(&ctx);
    let click = |app: &mut Studio, names: &[&str]| {
        for name in names {
            let pos = minimum::find(&ctx, app, name);
            minimum::click(&ctx, app, pos);
        }
    };
    let select = ["Audio off ▾", "Find outputs", "Desk · 48000 Hz"];
    click(&mut app, &select);
    assert!(!app.audible);
    click(&mut app, &["Cancel"]);
    click(&mut app, &select);
    click(&mut app, &["Headphones 3–4", "Use output"]);
    assert!(app.audible && app.cue_output);
    app.audio.simulate_loss();
    click(
        &mut app,
        &[
            "Output lost",
            "Find outputs",
            "Desk · 48000 Hz",
            "Use output",
        ],
    );
    assert!(app.audible && app.cue_output && !app.audio.failed());
    click(&mut app, &["Audio on ▾", "Mute output"]);
    assert!(!app.audible && !app.cue_output && app.audio.route().is_none());
}

#[test]
fn output_picker_preserves_stopped_deck_d_and_recording() {
    let mut app = Studio::new(4, None, false).unwrap();
    app.outputs.open = Audio::simulated;
    let route = Route {
        device: desk(),
        cue: false,
    };
    let track = Arc::new(Track {
        samples: vec![[0.; 2]; 480000],
        rate: 48000,
        key: None,
        grid: None,
        tags: Default::default(),
        overview: vec![],
        detail: Default::default(),
    });
    app.audio.edit(|e| {
        e.decks[3].load(track.clone());
        e.decks[3].toggle();
    });
    assert!(app.change_output(Some(&route)).is_err());
    app.audio.edit(|e| {
        e.decks[3].pause();
        e.decks[3].position = 19300.;
        e.crossfade = 0.25;
    });
    let path = std::env::temp_dir().join(format!("openplay-route-{}.wav", std::process::id()));
    app.audio.record_input.source = Source::Mix;
    app.audio.start_recording_at(path.clone()).unwrap();
    assert!(app.change_output(Some(&route)).is_err());
    app.audio.edit(|e| e.render(&mut [[0.; 2]; 256], 48000));
    app.audio.stop_recording();
    assert!(app.change_output(Some(&route)).is_err());
    let start = std::time::Instant::now();
    while matches!(app.audio.record_status(), Status::Finishing) {
        assert!(start.elapsed() < Duration::from_secs(5));
        app.audio.poll_recording();
        std::thread::sleep(Duration::from_millis(2));
    }
    app.change_output(Some(&route)).unwrap();
    assert!(app.audible && !app.cue_output);
    app.outputs.open = |_| Err("Gone".into());
    assert!(app.change_output(None).is_err());
    assert_eq!(app.audio.route(), Some(&route));
    assert_eq!(app.audio.record_input.source, Source::Mix);
    assert!(matches!(app.audio.record_status(),Status::Saved{path:p,..} if p==path));
    std::fs::remove_file(path).unwrap();
    app.audio.inspect(|e| {
        assert!(Arc::ptr_eq(e.decks[3].track.as_ref().unwrap(), &track));
        assert_eq!(e.decks[3].position, 19300.);
        assert!(!e.decks[3].playing);
        assert_eq!(e.crossfade, 0.25);
    });
}
