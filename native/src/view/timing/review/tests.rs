use super::*;
use std::time::{Duration, Instant};

#[test]
fn reanalysis_range_preview_uses_the_entered_limits_and_resets() {
    let mut samples = vec![[0.; 2]; 8000 * 40];
    for at in (1280..samples.len()).step_by(4000) {
        samples[at] = [1., -1.];
    }
    let track = Arc::new(Track {
        samples,
        rate: 8000,
        overview: vec![],
        grid: None,
        key: None,
        detail: Default::default(),
        tags: Default::default(),
    });
    let ctx = Context::default();
    let mut review = DriftCheck::default();
    let draw = |review: &mut DriftCheck, events| {
        ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    assert!(review.show(ui, 0, 1, &track, None, 0.).is_none());
                });
            },
        )
    };
    let click = |review: &mut DriftCheck, caption: &str| {
        let pos = draw(review, vec![])
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                Shape::Text(t) if t.galley.text() == caption => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {caption}"));
        for pressed in [true, false] {
            draw(
                review,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    draw(&mut review, vec![]);
    click(&mut review, "190");
    draw(&mut review, vec![Event::Text("65".into())]);
    click(&mut review, "Reanalyze beats");
    assert!(!review.range.valid() && review.pending.is_none());
    click(&mut review, "70");
    draw(&mut review, vec![Event::Text("55".into())]);
    click(&mut review, "Reanalyze beats");
    let end = Instant::now() + Duration::from_secs(5);
    while review.pending.is_some() {
        std::thread::sleep(Duration::from_millis(5));
        draw(&mut review, vec![]);
        assert!(Instant::now() < end);
    }
    let Some(Outcome::Fresh(Some(candidate))) = &review.result else {
        panic!("Missing preview for {:?}", review.range)
    };
    assert!((candidate.grid.bpm - 60.).abs() < 0.1);
    click(&mut review, "Discard");
    click(&mut review, "Reset range");
    assert_eq!(review.range, BpmRange::default());
}
