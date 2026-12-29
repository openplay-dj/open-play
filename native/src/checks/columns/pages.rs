use super::*;
use egui::{Modifiers, PointerButton, Shape};

fn bounds(out: &egui::FullOutput, name: &str) -> Rect {
    out.shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == name => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {name}"))
}

#[test]
fn metadata_pages_keep_preview_and_load_targets_stationary() {
    let mut app = Studio::new(4, None, false).unwrap();
    let row = app.library.add("test.wav".into());
    app.library.edit_row(row).overview = vec![[0.6, 0.3, 0.2]; 256].into();
    for field in Column::OPTIONAL {
        app.library.columns.set_visible(field, true);
    }
    let ctx = Context::default();
    view::style(&ctx);
    let mut draw = |width, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.))),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    };
    let check = |out: &egui::FullOutput, labels: &[&str]| {
        let mut right = 0.;
        for name in labels {
            let b = bounds(out, name);
            assert!(
                b.left() >= right,
                "{name} overlaps previous header at {right} {b:?}"
            );
            right = b.right();
        }
        let preview = out
            .shapes
            .iter()
            .find(|s| {
                matches!(&s.shape, Shape::Mesh(m) if !m.vertices.is_empty())
                    && s.clip_rect.size() == vec2(190., 24.)
            })
            .expect("missing preview");
        let title = bounds(out, "test");
        assert!(title.left() > preview.clip_rect.right());
        let targets = ["Relink", "A", "B", "C", "D"].map(|s| bounds(out, s));
        for b in targets {
            assert!((b.center().y - title.center().y).abs() < 4.);
        }
        (preview.clip_rect, title, targets)
    };
    let first = draw(970., vec![]);
    let pinned = check(
        &first,
        &[
            "Prepare",
            "History",
            "TRACK",
            "1/2 ›",
            "BPM",
            "KEY",
            "LENGTH",
            "ARTIST",
            "ALBUM",
            "PLAYS",
            "Autoplay off",
        ],
    );
    let pos = bounds(&first, "1/2 ›").center();
    for pressed in [true, false] {
        draw(
            970.,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    let second = draw(970., vec![]);
    assert_eq!(
        pinned,
        check(
            &second,
            &[
                "Prepare",
                "History",
                "TRACK",
                "‹ 2/2",
                "TYPE",
                "RATING",
                "COMMENT",
                "GENRE",
                "YEAR",
                "ADDED",
                "Autoplay off"
            ]
        )
    );
    let wide = draw(1360., vec![]);
    check(
        &wide,
        &[
            "TRACK",
            "BPM",
            "KEY",
            "LENGTH",
            "ARTIST",
            "ALBUM",
            "PLAYS",
            "TYPE",
            "RATING",
            "COMMENT",
            "GENRE",
            "YEAR",
            "ADDED",
            "Autoplay off",
        ],
    );
}
