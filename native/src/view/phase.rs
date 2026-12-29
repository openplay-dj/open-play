//! Read the same locked snapshot as the lanes. No separate timer or Sync writes.
use super::*;

#[derive(Clone, Copy)]
struct Pulse {
    beat: f64,
    bpm: f64,
    weak: bool,
}

fn pulse(d: &Channel) -> Option<Pulse> {
    let g = d.grid.as_ref()?;
    Some(Pulse {
        beat: g.beat_at(d.position),
        bpm: g.local_bpm(d.position) * d.rate * (1. + d.bend),
        weak: g.confidence < 0.28,
    })
}

// Positive lag means the next beat on this deck arrives later at equal tempo.
// The reference tempo converts a phase difference into milliseconds.
fn lag(reference: f64, deck: f64) -> f64 {
    let beats = reference - deck;
    beats - beats.round()
}

pub(super) fn sync_warning(s: &Snapshot, d: usize, bars: bool) -> Option<&'static str> {
    let follower = &s.decks[d];
    if !follower.synced || !follower.playing {
        return None;
    }
    let leader = s.decks.iter().find(|c| c.leader && c.playing)?;
    if bars && !(leader.bar_compatible && follower.bar_compatible) {
        return Some("Tempo only during short loops. Exit the loop and Shift-click to align bars.");
    }
    let master = pulse(leader)?;
    let deck = pulse(follower)?;
    let span = if bars { 4. } else { 1. };
    let ms = lag(master.beat / span, deck.beat / span) * span * 60000. / master.bpm;
    (ms.round() != 0.).then_some(if bars {
        "Tempo linked, bars offset. Shift-click to align bars or click to release Sync."
    } else {
        "Tempo linked, beats offset. Shift-click to align beats or click to release Sync."
    })
}

fn readout(d: &Channel, reference: Option<Pulse>) -> (String, Option<f64>) {
    if d.track.is_none() {
        return ("Empty".into(), None);
    }
    if d.reverse {
        return ("Reverse".into(), None);
    }
    if !d.playing {
        return (if d.synced { "Armed" } else { "Paused" }.into(), None);
    }
    let Some(p) = pulse(d) else {
        return ("No grid".into(), None);
    };
    if p.weak {
        return ("Weak grid".into(), None);
    }
    if d.leader {
        return (format!("Master  {:.2} BPM", p.bpm), None);
    }
    let Some(m) = reference else {
        return ("Select Master".into(), None);
    };
    if m.weak {
        return ("Weak master grid".into(), None);
    }
    let delta = lag(m.beat, p.beat);
    let ms = (delta * 60000. / m.bpm).round() as i32;
    let label = match ms.cmp(&0) {
        std::cmp::Ordering::Equal => "0 ms".into(),
        std::cmp::Ordering::Less => format!("{} ms early", -ms),
        std::cmp::Ordering::Greater => format!("{ms} ms late"),
    };
    let tempo = ((p.bpm - m.bpm) * 100.).round() as i32;
    (
        format!("{label}  {:+.2} BPM", tempo as f64 / 100.),
        Some(delta),
    )
}

pub(super) fn draw(ui: &mut Ui, s: &Snapshot, index: usize, area: Rect) {
    let d = &s.decks[index];
    let master = s.decks.iter().find(|c| c.leader && c.playing);
    let (caption, offset) = readout(d, master.and_then(pulse));
    let p = ui.painter().with_clip_rect(area);
    let c = area.center();
    let accent = CHANNEL[index];
    let beat = pulse(d)
        .filter(|p| !p.weak && d.playing)
        .map(|p| p.beat.floor().rem_euclid(4.) as usize);
    let bar = beat.map_or_else(|| "No beat".into(), |b| format!("Beat {} of 4", b + 1));
    let hint = format!(
        "Deck {} · {caption} · {bar}. Estimated grid phase only. Dots count groups of four from each grid origin.",
        NAMES[index]
    );
    let response = ui.interact(
        area,
        ui.id().with(("phase", index)),
        Sense::focusable_noninteractive(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &hint));
    if response.has_focus() {
        p.rect_stroke(area, 2., (1., ON), StrokeKind::Inside);
    }
    response.on_hover_text(hint);
    p.text(
        c - vec2(0., 7.),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(12.),
        INK,
    );
    let y = c.y + 8.;
    for dot in 0..4 {
        p.circle_filled(
            pos2(area.left() + 12. + dot as f32 * 10., y),
            3.,
            if beat == Some(dot) { accent } else { HOVER },
        );
    }
    if let Some(delta) = offset {
        let mid = pos2(c.x + 24., y);
        p.hline(mid.x - 56.0..=mid.x + 56., y, (1., HOVER));
        p.vline(mid.x, y - 5.0..=y + 5., (1., INK));
        p.circle_filled(mid + vec2(delta as f32 * 112., 0.), 3.5, accent);
    }
}

#[test]
fn nearest_grid_beat_distinguishes_early_late_and_bar_numbers() {
    assert_eq!(lag(158., 86.), 0.);
    assert!((lag(158.01, 85.99) - 0.02).abs() < 1e-10);
    assert!((lag(158.99, 87.01) + 0.02).abs() < 1e-10);
}
