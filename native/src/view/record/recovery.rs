use super::*;
use std::{fs, time::Instant};

#[test]
fn interrupted_recording_copy() {
    const CHILD: &str = "OPEN_PLAY_INTERRUPTED_RECORDING_FIXTURE";
    if let Some(root) = std::env::var_os(CHILD) {
        let path = std::path::PathBuf::from(root).join("Open Play 1798588520123.wav");
        let mut app = Studio::new(4, None, false).unwrap();
        assert!(!app.audible && !app.cue_output);
        app.audio.start_recording_at(path.clone()).unwrap();
        app.audio.edit(|e| {
            e.decks[0].load(Arc::new(crate::media::Track {
                samples: vec![[0.25, -0.5]; 65_536],
                rate: 48000,
                tags: Default::default(),
                grid: None,
                key: None,
                overview: vec![],
                detail: Default::default(),
            }));
            e.decks[0].toggle();
            for _ in 0..240 {
                e.render(&mut [[0.; 2]; 256], 48000);
            }
            // Hold the muted engine still until the real disk writer drains.
            let deadline = Instant::now() + Duration::from_secs(5);
            while !path.metadata().is_ok_and(|m| m.len() >= 44 + 240 * 256 * 6) {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(3));
            }
            std::process::exit(73);
        });
    }
    let dir = std::env::temp_dir().join(format!("openplay-interrupted-rec-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "view::record::recovery::interrupted_recording_copy",
            "--nocapture",
        ])
        .env(CHILD, &dir)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    let take = dir.join("Open Play 1798588520123.wav");
    let original = fs::read(&take).unwrap();
    let declared = u32::from_le_bytes(original[40..44].try_into().unwrap()) as usize / 6;
    assert_eq!(declared, 48000);
    let mut app = Studio::new(4, None, false).unwrap();
    app.audio.set_recording_dir(dir.clone());
    let ctx = Context::default();
    style(&ctx);
    let picker = app.picker.defer();
    for action in ["REC", "Recover interrupted WAV…"] {
        let pos = minimum::find(&ctx, &mut app, action);
        minimum::click(&ctx, &mut app, pos);
    }
    assert!(app.picker.pending());
    picker.send(Some(take.clone())).unwrap();
    minimum::find(&ctx, &mut app, "REC");
    crate::checks::recovery::settle(&mut app);
    assert!(app.message.starts_with("Recovered "), "{}", app.message);
    let copy = dir.join("Open Play 1798588520123 - recovered.wav");
    let restored = fs::read(&copy).unwrap();
    let decoded = crate::media::decode(&copy).unwrap();
    let unchanged = fs::read(&take).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(unchanged, original);
    assert_eq!(&restored[44..], &original[44..]);
    assert_eq!(decoded.samples.len(), (original.len() - 44) / 6);
    assert!(
        decoded.samples[declared..]
            .iter()
            .any(|s| s[1].abs() > 0.01)
    );
    eprintln!(
        "REC muted child: {declared} declared, {} decoded, original and payload byte-identical",
        decoded.samples.len()
    );
}
