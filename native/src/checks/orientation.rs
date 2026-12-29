use super::*;
use egui::{Color32, FullOutput, Shape};
use std::fs;

fn lanes(out: &FullOutput, count: usize, vertical: bool, phase: bool) {
    let tracks: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Mesh(mesh) = &s.shape
                && s.clip_rect.top() >= 46.
                && s.clip_rect.bottom() <= 247.
                && !mesh.vertices.is_empty()
            {
                Some(s.clip_rect)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(tracks.len(), count, "{tracks:?}");
    assert_eq!(
        out.shapes
            .iter()
            .filter(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text()=="NOW"))
            .count(),
        count
    );
    for (i, rect) in tracks.iter().enumerate() {
        let middle = rect.center();
        if vertical {
            let expected = 1360. * (i as f32 + 0.5) / count as f32;
            assert!((middle.x - expected).abs() < 1.);
            assert_eq!(middle.y, tracks[0].center().y);
        } else {
            assert_eq!(middle.x, tracks[0].center().x);
            assert!(i == 0 || rect.top() >= tracks[i - 1].bottom());
        }
        let (from, to) = if vertical {
            (rect.left_center(), rect.right_center())
        } else {
            (rect.center_top(), rect.center_bottom())
        };
        assert!(
            out.shapes.iter().any(|s| matches!(&s.shape,
                Shape::LineSegment {points: [a,b], stroke} if stroke.color == Color32::WHITE
                    && a.distance(from)<1. && b.distance(to)<1.
            )),
            "Missing playhead on lane {i} in {rect:?}"
        );
    }
    let paused = out
        .shapes
        .iter()
        .filter(|s| {
            matches!(&s.shape,
                Shape::Text(t) if t.galley.text()=="Paused" && t.pos.y < 247.
            )
        })
        .count();
    assert_eq!(paused, if phase { count - 1 } else { 0 });
}

fn controls(out: &FullOutput, count: usize) -> (Vec<Pos2>, Vec<Rect>) {
    let labels = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if matches!(t.galley.text(), "Stop" | "Mute") => Some(t.pos),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), count * 2);
    let previews = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Mesh(mesh)
                if !mesh.vertices.is_empty()
                    && s.clip_rect.top() > 247.
                    && s.clip_rect.width() >= 190.
                    && s.clip_rect.height() <= 68.1 =>
            {
                Some(s.clip_rect)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        previews
            .iter()
            .filter(|r| r.size() == vec2(190., 24.))
            .count(),
        1
    );
    assert_eq!(previews.len(), count + 1);
    (labels, previews)
}

#[test]
fn orientation_switch_keeps_controls_previews_positions_and_phase_on_two_and_four_decks() {
    let dir = std::env::temp_dir().join(format!("openplay-orientation-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let track = dir.join("drums.wav");
    let file = dir.join("settings.json");
    fs::write(&track, recovery::fixture_wav()).unwrap();
    let mut app = Studio::new(4, Some(file.clone()), false).unwrap();
    assert!(!app.audible && !app.cue_output && !app.library.vertical_waves);
    app.import(vec![track.clone(); 4], true);
    recovery::settle(&mut app);
    app.audio.edit(|e| {
        for (i, d) in e.decks.iter_mut().enumerate() {
            d.seek(0.25 + i as f64 * 0.125);
        }
        e.decks[0].toggle();
        e.crossfade = 0.25;
    });
    let ctx = Context::default();
    view::style(&ctx);
    let epoch = app.deck_epoch;
    let zoom = app.zoom;
    for count in [2, 4] {
        recovery::click_label(&mut app, &ctx, &format!("{count} decks"));
        assert_eq!(app.count, count);
        let before = frame(&mut app, &ctx, vec![]);
        lanes(&before, count, false, false);
        let fixed = controls(&before, count);
        for (x, vertical, phase) in [
            (288., true, false),
            (451., true, true),
            (288., false, true),
            (451., false, false),
        ] {
            click(&mut app, &ctx, x, 22.);
            assert_eq!((app.library.vertical_waves, app.phase), (vertical, phase));
            let out = frame(&mut app, &ctx, vec![]);
            lanes(&out, count, vertical, phase);
            assert_eq!(controls(&out, count), fixed);
            assert_eq!(app.deck_epoch, epoch);
            assert_eq!(app.zoom, zoom);
            let (playing, pos, cross) = app.audio.edit(|e| {
                (
                    e.decks.each_ref().map(|d| d.playing),
                    e.decks.each_ref().map(|d| d.position),
                    e.crossfade,
                )
            });
            assert_eq!(playing, [true, false, false, false]);
            assert!(pos[0] >= 20000.);
            assert_eq!(pos[1..], [30000., 40000., 50000.]);
            assert_eq!(cross, 0.25);
        }
    }
    click(&mut app, &ctx, 288., 22.);
    app.stop_all();
    drop(app);
    let saved = library::Library::open(Some(file.clone())).unwrap();
    assert!(saved.vertical_waves);
    fs::remove_file(track).unwrap();
    fs::remove_file(file).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn orientation_compact_header_switch_clear_of_zoom_and_deck_count() {
    let ctx = Context::default();
    view::style(&ctx);
    let mut app = Studio::new(4, None, false).unwrap();
    let mut draw = |events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    let before = draw(vec![]);
    let center = pos2(237., 22.);
    let target = Rect::from_center_size(center, vec2(30., 28.));
    for shape in before.shapes {
        if let Shape::Text(t) = shape.shape
            && t.pos.y < 44.
        {
            assert!(
                !target.intersects(t.galley.rect.translate(t.pos.to_vec2())),
                "{}",
                t.galley.text()
            );
        }
    }
    for pressed in [true, false] {
        let _ = draw(vec![
            Event::PointerMoved(center),
            Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    assert!(app.library.vertical_waves);
    assert_eq!((app.count, app.zoom), (4, 4.));
}
