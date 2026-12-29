use super::*;
use crate::{media::Track, studio::Studio};
use eframe::egui::*;

#[test]
fn paused_scratch_shows_pre_ceiling_peak_then_clears() {
    let mut app = Studio::new(4, None, false).unwrap();
    assert!(!app.audible && app.audio.stream.is_none());
    let track = Arc::new(Track {
        samples: vec![[0.25, -0.75]; 8000],
        rate: 8000,
        grid: None,
        tags: Default::default(),
        key: None,
        detail: Default::default(),
        overview: vec![],
    });
    app.audio
        .edit(|e| {
            e.master = 1.;
            e.decks[3].load(track);
            e.decks[3].gain = 1.;
            e.decks[3].trim_db = 6.;
            e.begin_scratch(3)?;
            e.decks[3].scratch_to(0.5, 1.);
            Ok::<_, &'static str>(())
        })
        .unwrap();

    // Wait for the muted mixer to publish a real block, without draining its peak.
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.audio.status.peak.load(Relaxed) == 0 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    let peak = f32::from_bits(app.audio.status.peak.load(Relaxed));
    assert!((peak - 0.75 * 10_f32.powf(6. / 20.)).abs() < 1e-5, "{peak}");
    app.audio.edit(|e| e.decks[3].stop());
    let output = f32::from_bits(app.audio.status.output_peak.load(Relaxed));
    assert!((output - 1.).abs() < 1e-5, "{output}");
    let ctx = Context::default();
    let mut draw = |now| {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(970., 700.))),
                time: Some(now),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        let mut clip = None;
        let labels: Vec<_> = out
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(t) => {
                    let text = t.galley.text();
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    if text.starts_with("CLIP   ") {
                        clip = Some(rect);
                    } else if text.starts_with("LIMIT   ") {
                        let top = clip.expect("clip warning above reduction");
                        assert!(top.bottom() <= rect.top(), "{top:?} overlaps {rect:?}");
                        assert!(top.union(rect).width() <= 148.);
                    }
                    Some(text.to_owned())
                }
                _ => None,
            })
            .collect();
        assert!(labels.iter().any(|s| s == "0 playing"));
        labels
            .into_iter()
            .filter(|s| s.ends_with("dBFS") || s.starts_with("LIMIT   "))
            .collect::<Vec<_>>()
    };
    let overload = ["CLIP   +3.5 dBFS", "LIMIT   3.5 dB"];
    assert_eq!(draw(0.), overload);
    assert_eq!(draw(0.3), overload);
    assert_eq!(draw(0.7), ["Master   −∞ dBFS"]);
}
