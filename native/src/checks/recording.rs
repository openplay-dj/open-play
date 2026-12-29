use super::*;
use crate::recording::Status;
use std::{fs, path::PathBuf, sync::Arc};

struct Takes(PathBuf);

impl Drop for Takes {
    fn drop(&mut self) {
        for name in ["one.wav", "duplicate.wav", "two.wav"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn source(samples: Vec<[f32; 2]>) -> Arc<media::Track> {
    Arc::new(media::Track {
        samples,
        rate: 48_000,
        key: None,
        grid: None,
        tags: Default::default(),
        overview: vec![],
        detail: Default::default(),
    })
}

#[test]
fn record_master_mix_excludes_cue_and_keeps_rapid_commands_on_one_take() {
    let dir = std::env::temp_dir().join(format!("openplay-takes-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let takes = Takes(dir);
    let duplicate = takes.0.join("duplicate.wav");
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && !app.cue_output);

    for (name, sign) in [("one.wav", 1.), ("two.wav", -1.)] {
        let path = takes.0.join(name);
        let program = source(
            (0..1024)
                .map(|i| [sign * (1 + i) as f32 / 2048., -sign * 0.250_012])
                .collect(),
        );
        let preview = source(vec![[0.75, -0.75]; 1024]);
        app.audio.start_recording_at(path.clone()).unwrap();
        app.audio.start_recording_at(duplicate.clone()).unwrap();

        // The muted worker can add silence around this edit, never inside it.
        let master = app.audio.edit(|e| {
            e.master = 0.5;
            e.cue_mix = 0.;
            e.decks[0].load(program);
            e.decks[0].gain = 1.;
            e.decks[0].toggle();
            let d = &mut e.decks[3];
            d.load(preview);
            d.headphone = true;
            d.gain = 0.;
            d.toggle();
            let mut master = [[0.; 2]; 1024];
            let mut phones = [[0.; 2]; 256];
            for chunk in master.chunks_mut(256) {
                e.render_with_cue(chunk, &mut phones, 48_000);
            }
            assert_eq!(master[1023], [sign * 0.25, -sign * 0.125_006]);
            assert_eq!(phones[255], [0.75, -0.75]);
            e.decks[0].pause();
            e.decks[3].pause();
            master
        });
        app.audio.stop_recording();
        app.audio.stop_recording();
        let deadline = Instant::now() + Duration::from_secs(5);
        let frames = loop {
            app.audio.poll_recording();
            match app.audio.record_status() {
                Status::Saved {
                    path: saved,
                    frames,
                    warning,
                } => {
                    assert_eq!(saved, path.as_path());
                    assert_eq!(warning, None);
                    break frames;
                }
                Status::Failed(error) => panic!("Recording failed: {error}"),
                _ => {
                    assert!(Instant::now() < deadline, "Recording never finalized");
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        };
        assert!(!duplicate.exists());
        let recorded = media::decode(&path).unwrap();
        assert_eq!(recorded.rate, 48_000);
        assert_eq!(recorded.samples.len() as u64, frames);
        let mut signal = recorded.samples.iter().skip_while(|s| **s == [0.; 2]);
        for expected in master {
            let actual = signal.next().expect("Missing master frames");
            for (got, want) in actual.iter().zip(expected) {
                assert!(
                    (got - want).abs() <= 2. / 8_388_608.,
                    "{actual:?} vs {expected:?}"
                );
            }
        }
        assert!(
            signal.all(|x| *x == [0.; 2]),
            "Unexpected audio outside the mix"
        );
    }
    assert_eq!(fs::read_dir(&takes.0).unwrap().count(), 2);
}
