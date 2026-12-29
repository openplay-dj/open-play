mod alternate;
mod analysis;
mod audition;
mod autoplay;
mod backup;
mod columns;
pub(crate) mod cost;
mod crate_management;
mod crate_rename;
mod details;
mod doubles;
mod during_import;
mod folders;
mod grid_restore;
mod hot_pads;
mod identity;
mod interruption;
mod library_mix;
mod master_restore;
mod metadata_select;
mod midi;
mod navigation;
mod orientation;
mod ownership;
mod pad_keys;
mod pitch_controls;
mod pitch_play;
mod playlist_drag;
mod preparation;
mod preview_retry;
mod previous;
mod quantize;
mod recording;
pub(crate) mod recovery;
mod reimport;
mod relink;
mod relocate;
mod replacement;
mod rescan;
mod reverse;
mod roll_music;
mod scratch_banks;
mod seek;
mod setlist;
mod slicer;
mod slicer_keys;
mod smart;
mod smart_mix;
mod sort_anchor;
mod sort_memory;
mod sync_mix;
mod tempo_controls;
mod transport_keys;
mod zoom;
use super::*;
use egui::{Context, Event, Pos2, RawInput, Rect, pos2, vec2};
use std::time::{Duration, Instant};
use studio::Studio;

fn frame(app: &mut Studio, ctx: &Context, events: Vec<Event>) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 900.))),
        events,
        ..Default::default()
    };
    ctx.run(input, |ctx| app.draw(ctx))
}

fn click(app: &mut Studio, ctx: &Context, x: f32, y: f32) {
    for pressed in [true, false] {
        pointer(app, ctx, x, y, pressed);
    }
}
fn pointer(app: &mut Studio, ctx: &Context, x: f32, y: f32, pressed: bool) {
    let pos = pos2(x, y);
    frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ],
    );
}

#[test]
#[ignore = "requires OPEN_PLAY_TEST_TRACKS with four local files"]
fn local_four_deck_mix() {
    let paths = std::env::split_paths(&std::env::var_os("OPEN_PLAY_TEST_TRACKS").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 4);
    let state = std::env::temp_dir().join(format!("openplay-mix-{}.json", std::process::id()));
    assert!(!state.exists());
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let start = Instant::now();
    app.import(paths, true);
    while app.busy() {
        app.tick();
        assert!(start.elapsed() < Duration::from_secs(180));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.message.is_empty(), "{}", app.message);
    assert!(app.loaded.iter().all(Option::is_some));
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            assert!(!d.playing);
            d.seek(0.28 + i as f64 * 0.08);
        }
    });
    let ctx = Context::default();
    view::style(&ctx);
    let first = frame(&mut app, &ctx, vec![]);
    assert!(
        !ctx.tessellate(first.shapes, first.pixels_per_point)
            .is_empty()
    );
    let bpms = app
        .library
        .rows
        .iter()
        .map(|r| r.bpm.unwrap())
        .collect::<Vec<_>>();
    println!("Source BPM {bpms:?}");
    click(&mut app, &ctx, 101., 391.);
    click(&mut app, &ctx, 1324., 265.);
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        assert!(e.decks[1].synced && !e.decks[1].playing);
        assert_eq!(e.decks[0].rate, 1.);
    });
    for (x, y) in [
        (897., 391.),
        (101., 579.),
        (897., 579.),
        (521., 455.),
        (1324., 455.),
    ] {
        click(&mut app, &ctx, x, y);
    }
    assert_group(&app);
    click(&mut app, &ctx, 1295., 23.);
    for (x, y) in [(101., 391.), (897., 391.), (101., 579.), (897., 579.)] {
        click(&mut app, &ctx, x, y);
    }
    assert_group(&app);
    for (x, y) in [(521., 455.), (1324., 455.)] {
        click(&mut app, &ctx, x, y);
    }
    let original = app
        .audio
        .edit(|e| e.decks[1].grid.as_ref().unwrap().frame_at(1.));
    app.change_grid(
        1,
        studio::timing::Timing {
            shift: 0.01,
            ..Default::default()
        },
    );
    app.audio.edit(|e| {
        let b = &e.decks[1];
        assert!(
            (b.grid.as_ref().unwrap().frame_at(1.)
                - original
                - 0.01 * b.track.as_ref().unwrap().rate as f64)
                .abs()
                < 1e-5
        );
        assert!(b.synced);
    });
    app.audio.edit(|e| {
        let mut frames = [[0.; 2]; 2048];
        assert!(e.decks.iter().all(|d| d.playing));
        let start = e.decks.each_ref().map(|d| d.position);
        e.master = 1.;
        e.render(&mut frames, 48000);
        println!("Master before ceiling {}", e.master_peak);
        e.master = 0.7;
        for (d, before) in e.decks.iter().zip(start) {
            assert!(d.position > before);
        }
        assert!(
            frames
                .iter()
                .flatten()
                .all(|x| x.is_finite() && x.abs() <= 1.)
        );
        assert!(frames.iter().flatten().any(|x| x.abs() > 0.001));
        assert!(e.peaks.iter().all(|v| *v > 0.));
        println!(
            "Four pre-crossfader peaks {:?}. All positions advanced.",
            e.peaks
        );
    });
    click(&mut app, &ctx, 215., 375.);
    assert!(app.audio.edit(|e| e.decks[0].loop_range().is_some()));
    click(&mut app, &ctx, 198., 401.);
    assert_eq!(app.audio.edit(|e| e.decks[0].loop_beats), 2);
    click(&mut app, &ctx, 215., 375.);
    assert!(app.audio.edit(|e| e.decks[0].loop_range().is_none()));
    click(&mut app, &ctx, 397., 374.);
    pointer(&mut app, &ctx, 397., 401., true);
    app.audio.edit(|e| {
        assert!((e.decks[0].rate - 1.001).abs() < 1e-8);
        assert!(e.decks[0].bend > 0.);
        assert!(!e.decks[2].synced);
    });
    pointer(&mut app, &ctx, 397., 401., false);
    assert_eq!(app.audio.edit(|e| e.decks[0].bend), 0.);
    click(&mut app, &ctx, 169., 23.);
    assert_eq!(app.count, 4, "playing C/D cannot disappear");
    click(&mut app, &ctx, 1295., 23.);
    assert!(app.audio.edit(|e| e.decks.iter().all(|d| !d.playing)));
    click(&mut app, &ctx, 169., 23.);
    assert_eq!(app.count, 2);
    click(&mut app, &ctx, 237., 23.);
    assert_eq!(app.count, 4);
    assert!(
        app.audio
            .edit(|e| e.decks.iter().all(|d| d.track.is_some() && !d.playing))
    );
    settle_writer(&mut app);
    drop(app);
    let library = library::Library::open(Some(state.clone())).unwrap();
    std::fs::remove_file(state).unwrap();
    assert_eq!(library.rows.len(), 4);
    assert_eq!(library.rows[1].timing.shift, 0.01);
    assert!(
        library
            .rows
            .iter()
            .all(|row| !row.overview.is_empty() && row.seconds > 0.)
    );
}

fn assert_group(app: &Studio) {
    app.audio.edit(|e| {
        assert_eq!(e.master_deck, Some(0));
        let beats = e
            .decks
            .each_ref()
            .map(|d| d.grid.as_ref().unwrap().beat_at(d.position));
        let diff = beats.map(|b| b - beats[0] - (b - beats[0]).round());
        println!("Follower phase residuals in beats {diff:?}");
        assert_eq!(e.decks[0].rate, 1.);
        assert!(e.decks[1..].iter().all(|d| d.synced && d.playing));
        assert!(diff.iter().all(|x| x.abs() < 0.0001));
    });
}

fn settle_writer(app: &mut Studio) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.saving() {
        app.tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn text_position(app: &mut Studio, ctx: &Context, text: &str) -> Pos2 {
    frame(app, ctx, vec![])
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        // The same song can appear on multiple decks above the library.
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or_else(|| panic!("Missing {text}"))
}
