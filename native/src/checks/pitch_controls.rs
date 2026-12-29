use super::*;
use recovery::{click_label, fixture_wav, settle};
use std::sync::Arc;

#[test]
fn performance_pitch_changes_only_the_selected_deck() {
    let path = std::env::temp_dir().join(format!(
        "openplay-pitch-controls-{}.wav",
        std::process::id()
    ));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &fixture_wav()).unwrap();
    drop(file);

    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(vec![path.clone(); 4], true);
    settle(&mut app);
    // Pin key labels so this checks the controls independently of detection.
    let mut a = media::decode(&path).unwrap();
    let mut d = media::decode(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    a.key = Some("C#m".into());
    d.key = Some("Am".into());
    let sources = app.audio.edit(|e| {
        e.decks[0].load(Arc::new(a));
        e.decks[3].load(Arc::new(d));
        e.decks[0].toggle();
        e.decks[3].toggle();
        e.decks[2].set_pitch(true, 4).unwrap();
        e.decks.each_ref().map(|deck| deck.track.clone().unwrap())
    });
    let epoch = app.deck_epoch;
    let ctx = Context::default();
    view::style(&ctx);
    app.pads = Some(3);
    let state = |app: &Studio| {
        app.audio.edit(|e| {
            let target = &e.decks[3];
            (target.key_lock, target.key_shift, target.key_sync)
        })
    };
    let badge = |app: &mut Studio, name: &str| {
        let pos = tempo_controls::label(&frame(app, &ctx, vec![]), name);
        assert!(
            pos.x < 42. && pos.y > 190.,
            "D lane badge {name} at {pos:?}"
        );
    };
    click_label(&mut app, &ctx, "Key +");
    assert_eq!(state(&app), (true, 1, false), "{}", app.message);
    badge(&mut app, "K+1");
    click_label(&mut app, &ctx, "Key Lock");
    assert_eq!(state(&app), (false, 1, false));
    click_label(&mut app, &ctx, "Key −");
    assert_eq!(state(&app), (true, 0, false));
    click_label(&mut app, &ctx, "Key −");
    assert_eq!(state(&app), (true, -1, false));
    click_label(&mut app, &ctx, "Reset key");
    assert_eq!(state(&app), (true, 0, false));
    badge(&mut app, "LOCK");
    click_label(&mut app, &ctx, "Key Sync");
    assert_eq!(state(&app), (true, -1, true), "{}", app.message);
    click_label(&mut app, &ctx, "Key Sync");
    assert_eq!(state(&app), (true, -1, false));
    assert_eq!(app.pads, Some(3));
    assert_eq!(epoch, app.deck_epoch);
    app.audio.edit(|e| {
        assert!(e.decks[0].playing && e.decks[3].playing);
        assert!(!e.decks[0].key_lock && e.decks[0].key_shift == 0);
        assert!(e.decks[2].key_lock && e.decks[2].key_shift == 4 && !e.decks[2].playing);
        for (deck, track) in e.decks.iter().zip(&sources) {
            assert!(Arc::ptr_eq(deck.track.as_ref().unwrap(), track));
            assert!(!track.overview.is_empty());
        }
    });
    let press = |app: &mut Studio, key, modifiers| {
        frame(
            app,
            &ctx,
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .collect(),
        );
    };
    let locks = |app: &Studio| app.audio.edit(|e| e.decks.each_ref().map(|d| d.key_lock));
    press(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert_eq!(locks(&app), [false, false, true, true]);
    app.pads = None;
    press(&mut app, egui::Key::F5, egui::Modifiers::CTRL);
    assert_eq!(locks(&app), [false, false, true, true]);
    press(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    press(&mut app, egui::Key::F10, egui::Modifiers::NONE);
    assert_eq!(locks(&app), [true, true, true, true]);
    app.stop_all();
}

#[test]
#[ignore = "requires four distinct local audio paths in OPEN_PLAY_TEST_TRACKS"]
fn muted_local_pitch_mix() {
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible);
    app.import(paths, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.busy() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.loaded.iter().all(Option::is_some));
    assert_eq!(app.library.rows.len(), 4);
    assert!(app.library.rows.iter().all(|r| !r.overview.is_empty()));
    for (d, shift) in [0, 3, -2, 7].into_iter().enumerate() {
        app.set_pitch(d, true, shift);
        app.act(d, engine::Deck::toggle);
    }
    app.audio.edit(|e|{
        let mut timings=[0u128;800];
        let mut block=[[0.;2];256];
        let mut peaks=[0f32;4];
        for (i,rate) in [1.06,0.96,1.02,0.94].into_iter().enumerate(){
            e.set_rate(i,rate).unwrap();
            e.decks[i].seek(0.4);
        }
        let starts=e.decks.each_ref().map(|d|d.position);
        for time in &mut timings{
            let start=Instant::now();
            e.render(&mut block,48000);
            *time=start.elapsed().as_micros();
            assert!(block.iter().flatten().all(|v|v.is_finite()));
            for (max,x) in peaks.iter_mut().zip(e.peaks){*max=max.max(x);}
        }
        for (i,d) in e.decks.iter().enumerate(){
            assert!(d.key_lock && d.playing && peaks[i]>0.);
            let motion=timings.len() as f64 * 256. * d.rate * d.track.as_ref().unwrap().rate as f64 / 48000.;
            assert!((d.position-starts[i]-motion).abs()<0.01);
        }
        let slow=timings.iter().enumerate().filter(|(_,t)|**t>5333).take(8).collect::<Vec<_>>();
        println!("Offline blocks above 5333 us (first 8): {slow:?}");
        timings.sort_unstable();
        println!("4 locked decks, 800 offline 256-frame blocks at 48 kHz. median/p95/max = {}/{}/{} us. peaks {peaks:?}",timings[400],timings[759],timings[799]);
    });
}
