use super::*;
use crate::recording::Status;
use std::{fs, path::PathBuf, sync::Arc};

struct Takes(PathBuf);

impl Drop for Takes {
    fn drop(&mut self) {
        for name in ["one.wav", "duplicate.wav", "two.wav", "mix.wav"] {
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
            e.mixer.mono = sign < 0.;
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
            let stereo = [sign * 0.25, -sign * 0.125_006];
            if e.mixer.mono {
                let average = (stereo[0] + stereo[1]) * 0.5;
                assert_eq!(master[1023], [average; 2]);
                assert_ne!(master[0][0], master[0][1]);
            } else {
                assert_eq!(master[1023], stereo);
            }
            assert_eq!(phones[255], [0.75, -0.75]);
            e.decks[0].pause();
            e.decks[3].pause();
            // The recorded take must retain the original stereo image in both modes.
            std::array::from_fn::<_, 1024, _>(|i| {
                [sign * (1 + i) as f32 / 4096., -sign * 0.125_006]
            })
        });
        app.audio.stop_recording();
        app.audio.stop_recording();
        let deadline = Instant::now() + Duration::from_secs(5);
        let frames = loop {
            app.audio.poll_recording();
            match app.audio.record_status() {
                Status::Saved {
                    path: saved,
                    parts: 1,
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

#[test]
fn record_pre_master_preserves_mix_and_excludes_headphones_at_zero_output() {
    use crate::recording::Source;
    let dir = std::env::temp_dir().join(format!("openplay-premaster-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let takes = Takes(dir);
    let path = takes.0.join("mix.wav");
    let mut app = Studio::new(4, None, false).unwrap();
    app.audio.record_input.source = Source::Mix;
    app.audio.start_recording_at(path.clone()).unwrap();
    let program = source(vec![[0.25, -0.5]; 4096]);
    let listener = source(vec![[0.75, 0.75]; 4096]);
    let (main, silent, phones, peak) = app.audio.edit(|e| {
        e.master = 0.;
        e.cue_mix = 0.;
        e.crossfade = -1.;
        e.decks[2].load(program);
        e.decks[2].gain = 0.5;
        e.decks[2].toggle();
        e.decks[3].load(listener);
        e.decks[3].headphone = true;
        e.decks[3].toggle();
        let mut output = [[0.; 2]; 512];
        let mut phones = output;
        e.render_with_cue(&mut output, &mut phones, 48000);
        let silent = output.iter().all(|v| *v == [0.; 2]);
        e.master = 1.;
        e.render(&mut output, 48000);
        let main = output[511];
        let tap = e.recording.as_mut().unwrap();
        let peak = tap.take_peak();
        tap.trim(-6.0206);
        e.render(&mut output, 48000);
        e.decks[2].muted = true;
        e.render(&mut output, 48000);
        e.decks[2].pause();
        e.decks[3].pause();
        (main, silent, phones[511], peak)
    });
    app.audio.stop_recording();
    drop(app);
    assert!(silent);
    assert_eq!(main, [0.125, -0.25]);
    assert_eq!(phones, [0.75; 2]);
    assert_eq!(peak, 0.25);
    let recorded = media::decode(&path).unwrap();
    let frames = recorded.samples.iter().position(|f| *f != [0.; 2]).unwrap();
    let mix = &recorded.samples[frames..];
    assert!(mix[..1024].iter().all(|f| *f == main));
    assert!((mix[1535][0] - 0.0625).abs() < 1e-6);
    assert!(mix[1792..].iter().all(|f| *f == [0.; 2]));
}

#[test]
fn master_output_limits_stereo_recording_but_preserves_mix_and_cue() {
    use crate::recording::Source;
    let dir = std::env::temp_dir().join(format!("openplay-limit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let takes = Takes(dir);
    let input = [0.75, -0.1875];
    let mix = [0.5625, -0.140625];
    // Doubling the mix produces [1.125, -0.28125]. Independent clipping
    // would leave the right side too loud, breaking the original 4:1 ratio.
    let limited = [1., -0.25];
    for (name, tap, expected) in [
        ("one.wav", Source::Master, limited),
        ("two.wav", Source::Mix, mix),
    ] {
        let path = takes.0.join(name);
        let mut app = Studio::new(4, None, false).unwrap();
        assert!(!app.audible && !app.cue_output);
        app.audio.record_input.source = tap;
        app.audio.start_recording_at(path.clone()).unwrap();
        let program = source(vec![input; 1024]);
        let (main, cue) = app.audio.edit(|e| {
            e.master = 1.;
            e.mixer.master_db = 6.0206;
            e.cue_mix = 0.;
            let deck = &mut e.decks[0];
            deck.load(program);
            deck.gain = 0.75;
            deck.headphone = true;
            deck.toggle();
            let mut main = [[0.; 2]; 512];
            let mut phones = main;
            e.render_with_cue(&mut main, &mut phones, 48_000);
            e.decks[0].pause();
            (main, phones[511])
        });
        app.audio.stop_recording();
        drop(app);
        assert_eq!(cue, input);
        assert!(main.iter().all(|frame| *frame == limited));
        let take = media::decode(&path).unwrap();
        let mut signal = take.samples.iter().skip_while(|s| **s == [0.; 2]);
        for _ in main {
            let frame = signal.next().expect("Missing recorded frame");
            for (got, want) in frame.iter().zip(expected) {
                assert!((got - want).abs() <= 2. / 8_388_608., "{tap:?} {frame:?}");
            }
        }
        assert!(signal.all(|f| *f == [0.; 2]));
    }
}
