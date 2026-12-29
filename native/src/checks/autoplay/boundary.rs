use super::super::{Context, Studio, frame, pointer, recovery, text_position};
use crate::{egui::Shape, engine::Deck, view};
use std::fs;

fn near_end(app: &mut Studio, decks: &[usize]) {
    for &d in decks {
        app.act(d, Deck::toggle);
    }
    app.audio.edit(|e| {
        for &d in decks {
            e.decks[d].seek(0.999);
        }
        e.render(&mut [[0.; 2]; 128], 8000);
    });
}

fn with_tracks(tag: &str, check: impl FnOnce(&mut Studio, &Context)) {
    let dir = std::env::temp_dir().join(format!("openplay-{tag}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let paths = ["ending.wav", "next.wav"].map(|p| dir.join(p));
    for path in &paths {
        fs::write(path, recovery::fixture_wav()).unwrap();
    }
    let mut app = Studio::new(4, None, false).unwrap();
    app.import(vec![paths[0].clone(); 4], true);
    recovery::settle(&mut app);
    assert_eq!(app.library.add(paths[1].clone()), 1);
    app.set_autoplay(true);
    let ctx = Context::default();
    view::style(&ctx);
    frame(&mut app, &ctx, vec![]);
    struct Files(std::path::PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _files = Files(dir);
    check(&mut app, &ctx);
    assert!(!app.audible);
    app.stop_all();
}

#[test]
fn boundary_press_stops_c_before_browser_observes_end_without_canceling_d() {
    with_tracks("stop-end", |app, ctx| {
        let stop = frame(app, ctx, vec![])
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(t) if t.galley.text() == "Stop" && t.pos.x < 680. => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        near_end(app, &[2, 3]);
        pointer(app, ctx, stop.x, stop.y, true);
        assert_eq!(app.autoplay_pending(3), Some(1));
        recovery::settle(app);
        assert_eq!(app.timing_row(2), Some(0), "C replaced under Stop");
        assert_eq!(app.timing_row(3), Some(1));
        assert!(
            app.audio
                .edit(|e| !e.decks[2].playing && e.decks[3].playing)
        );
        pointer(app, ctx, stop.x, stop.y, false);
        assert_eq!(app.library.rows[1].plays, 1);
        assert_eq!(app.audio.edit(|e| e.decks[2].position), 0.);
    });
}

#[test]
fn boundary_press_two_decks_during_autoplay_keeps_a_and_retires_hidden_starts() {
    with_tracks("hide-end", |app, ctx| {
        let mode = text_position(app, ctx, "2 decks");
        near_end(app, &[0, 2, 3]);
        frame(app, ctx, vec![]);
        assert_eq!(app.autoplay_pending(2), Some(1));
        app.tick();
        pointer(app, ctx, mode.x, mode.y, true);
        recovery::settle(app);
        pointer(app, ctx, mode.x, mode.y, false);
        assert_eq!(app.count, 2, "{}", app.message);
        assert_eq!(app.library.rows[1].plays, 1);
        assert!(app.audio.edit(|e| e.decks[0].playing));
        app.set_count(4);
        for d in [2, 3] {
            assert_eq!(app.timing_row(d), Some(0));
            assert!(!app.audio.edit(|e| e.decks[d].playing));
        }
    });
}

#[test]
fn autoplay_toggle_leaves_manual_file_drop_alone() {
    with_tracks("drop-autoplay", |app, ctx| {
        let toggle = text_position(app, ctx, "Autoplay on");
        let file = app.library.rows[1].path.clone();
        app.drop_files(vec![file], Some(3), true);
        app.request(0, 0); // Keep worker polling after input in this frame.
        pointer(app, ctx, toggle.x, toggle.y, true);
        pointer(app, ctx, toggle.x, toggle.y, false);
        recovery::settle(app);
        assert!(!app.autoplay_enabled());
        assert_eq!(app.timing_row(3), Some(1));
        assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    });
}

#[test]
fn clear_prepare_press_blocks_a_new_end_before_release() {
    with_tracks("clear-end", |app, ctx| {
        assert!(app.library.add_to_prepare(1));
        recovery::click_label(app, ctx, "Prepare");
        recovery::click_label(app, ctx, "Clear Prepare…");
        frame(app, ctx, vec![]);
        let confirm = text_position(app, ctx, "Clear Prepare");
        near_end(app, &[1]);
        pointer(app, ctx, confirm.x, confirm.y, true);
        assert!(app.autoplay_pending(1).is_none());
        assert_eq!(app.library.prepared(), [1]);
        pointer(app, ctx, confirm.x, confirm.y, false);
        assert!(app.library.prepared().is_empty());
        assert_eq!(app.timing_row(1), Some(0));
        assert!(app.autoplay_enabled());
    });
}

#[test]
fn autoplay_waits_for_a_real_end_without_relocking_every_draw() {
    with_tracks("idle-lock", |app, ctx| {
        let locks = |app: &mut Studio| {
            frame(app, ctx, vec![]);
            crate::checks::cost::take();
            frame(app, ctx, vec![]);
            crate::checks::cost::take()
        };
        let enabled = locks(app);
        app.set_autoplay(false);
        let disabled = locks(app);
        println!("Autoplay on {enabled:?}, off {disabled:?}");
        assert_eq!(enabled.locks, disabled.locks);
    });
}
