use super::*;
use std::sync::{Arc, Weak};

#[derive(Default)]
struct Column {
    index: Option<i64>,
    value: (f32, [f32; 3]),
}

/// One window per deck. Source-aligned bins can slide by subpixels while the
/// grid and playhead use the exact clock. A weak key cannot pin decoded PCM.
#[derive(Default)]
pub struct Scroll {
    track: Weak<Track>,
    step: f64,
    slots: Vec<Column>,
    paused: Option<(i64, Lane, Shape)>,
}

impl Scroll {
    fn prepare(&mut self, track: &Arc<Track>, span: f64, count: usize) {
        let step = span / count as f64;
        // A tiny Sync correction can reuse the bins. Keep the time-to-screen
        // projection exact, and re-bin at a quarter-column change across the view.
        if self.track.as_ptr() != Arc::as_ptr(track)
            || self.slots.len() != count + 2
            || (self.step - step).abs() * count as f64 > 0.25 * step
        {
            self.track = Arc::downgrade(track);
            self.step = step;
            self.paused = None;
            self.slots.clear();
            self.slots.resize_with(count + 2, Column::default);
        }
    }

    fn read(&mut self, track: &Track, index: i64) -> (f32, [f32; 3]) {
        let slot = index.rem_euclid(self.slots.len() as i64) as usize;
        let cell = &mut self.slots[slot];
        if cell.index != Some(index) {
            let at = |i: i64| ((i as f64 * self.step).ceil() as usize).min(track.samples.len());
            cell.value = track
                .detail
                .column(&track.samples, at(index), at(index + 1));
            cell.index = Some(index);
        }
        cell.value
    }

    pub fn draw(
        &mut self,
        p: &Painter,
        lane: Lane,
        track: &Arc<Track>,
        position: f64,
        source_seconds: f64,
        paused: bool,
    ) {
        let rect = lane.rect;
        let Some(p) = background(p, rect) else { return };
        let span = source_seconds * track.rate as f64;
        if !track.samples.is_empty() && span.is_finite() && span > 0. && position.is_finite() {
            let max = (span.floor() as usize).clamp(1, 2048);
            let count = ((lane.along() * p.pixels_per_point()).ceil() as usize).clamp(1, max);
            self.prepare(track, span, count);
            let start = position - span / 2.;
            let first = (start / self.step).floor() as i64;
            let n = self.slots.len();
            let scale = lane.along() as f64 / span;
            let mut area = lane;
            let axis = usize::from(lane.vertical);
            area.rect.min[axis] += ((first as f64 * self.step - start) * scale) as f32;
            area.rect.max[axis] = area.rect.min[axis] + (n as f64 * self.step * scale) as f32;
            // Other decks keep repainting while this one waits for a load.
            // Reuse only the projected mesh. Ticks and playhead remain live.
            if paused
                && let Some((index, bounds, shape)) = &self.paused
                && first == *index
                && area == *bounds
            {
                p.add(shape.clone());
            } else {
                let shape = column_shape(area, n, |i| self.read(track, first + i as i64));
                self.paused = paused.then(|| (first, area, shape.clone()));
                p.add(shape);
            }
        }
        if lane.vertical {
            p.hline(rect.x_range(), rect.center().y, (3., Color32::BLACK));
            p.hline(rect.x_range(), rect.center().y, (1.5, Color32::WHITE));
        } else {
            playhead(&p, rect, rect.center().x);
        }
    }
}

#[cfg(test)]
fn impulse(spike: usize) -> Arc<Track> {
    let mut samples = vec![[0.; 2]; 1200];
    samples[spike] = [0.9; 2];
    Arc::new(Track {
        detail: Detail::new(&samples, 44100),
        samples,
        rate: 44100,
        grid: None,
        overview: vec![],
        key: None,
        tags: Default::default(),
    })
}

#[test]
fn paused_lane_reuses_mesh_until_seek_resize_replacement_or_play() {
    use eframe::egui::{Context, LayerId, vec2};

    let ctx = Context::default();
    let mut cache = Scroll::default();
    let mut draw = |track: &Arc<Track>, pos, rect, paused| {
        let output = ctx.run(Default::default(), |ctx| {
            let p = ctx.layer_painter(LayerId::background());
            cache.draw(
                &p,
                Lane {
                    rect,
                    vertical: false,
                },
                track,
                pos,
                1000. / 44100.,
                paused,
            );
        });
        output
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap()
    };
    let track = impulse(317);
    let rect = Rect::from_min_size(pos2(10., 20.), vec2(100., 30.));
    let first = draw(&track, 500., rect, true);
    assert!(Arc::ptr_eq(&first, &draw(&track, 500., rect, true)));
    let moved = draw(&track, 600., rect, true);
    assert!(moved.calc_bounds().left() < first.calc_bounds().left());
    let wider = rect.with_max_x(210.);
    let resized = draw(&track, 600., wider, true);
    assert!(resized.calc_bounds().left() > moved.calc_bounds().left());
    assert_eq!(Arc::strong_count(&track), 1);
    let replacement = impulse(642);
    let next = draw(&replacement, 600., wider, true);
    assert!(next.calc_bounds().left() > resized.calc_bounds().left());
    assert!(!Arc::ptr_eq(&next, &draw(&replacement, 600., wider, false)));
    assert!(cache.paused.is_none());
}

#[test]
fn orientation_projects_impulse_down_and_reuses_only_matching_paused_mesh() {
    use eframe::egui::{Context, LayerId, vec2};

    let ctx = Context::default();
    let mut cache = Scroll::default();
    let track = impulse(317);
    let rect = Rect::from_min_size(pos2(10., 20.), vec2(100., 100.));
    let mut draw = |vertical, position| {
        let output = ctx.run(Default::default(), |ctx| {
            let p = ctx.layer_painter(LayerId::background());
            cache.draw(
                &p,
                Lane { rect, vertical },
                &track,
                position,
                1000. / 44100.,
                true,
            );
        });
        output
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap()
    };
    let horizontal = draw(false, 500.);
    let vertical = draw(true, 500.);
    assert!(!Arc::ptr_eq(&horizontal, &vertical));
    assert!(Arc::ptr_eq(&vertical, &draw(true, 500.)));
    let across = horizontal.calc_bounds();
    let down = vertical.calc_bounds();
    assert!(across.x_range().contains(41.7));
    assert!(down.y_range().contains(51.7));
    assert_eq!(down.center().x, rect.center().x);
    assert_eq!(across.width(), down.height());
    assert!(down.width() > down.height());
    assert!(draw(true, 600.).calc_bounds().y_range().contains(41.7));
    assert_eq!(draw(false, 500.).calc_bounds(), across);
}

#[test]
fn scrolling_matches_source_after_wrap_seek_zoom_and_replacement() {
    let mut cache = Scroll::default();
    for spike in [317, 642] {
        let track = impulse(spike);
        for (span, first) in [(400., -3), (400., 5), (400., 14), (400., 4), (800., 0)] {
            cache.prepare(&track, span, 10);
            let mut seen = vec![];
            for i in first..first + 12 {
                if cache.read(&track, i).0 > 0. {
                    seen.push(i);
                }
            }
            let expected = (spike as f64 / cache.step).floor() as i64;
            assert_eq!(
                seen,
                (first..first + 12)
                    .filter(|&i| i == expected)
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(Arc::strong_count(&track), 1);
    }
}
