use super::*;
use eframe::egui::cache::{ComputerMut, FrameCache};
use std::{
    hash::{Hash, Hasher},
    sync::{Arc, Weak},
};

pub fn overview(p: &Painter, rect: Rect, track: &Arc<Track>, position: f64, cue: f64) {
    let Some(p) = background(p, rect) else { return };
    paint(&p, rect, track, &track.overview);
    let x = |fraction: f64| rect.left() + rect.width() * fraction.clamp(0., 1.) as f32;
    {
        let x = x(cue);
        let y = rect.top();
        let size = (rect.height() * 0.25).min(6.);
        p.vline(x, rect.y_range(), (1., CUE));
        p.add(Shape::convex_polygon(
            vec![pos2(x - size, y), pos2(x + size, y), pos2(x, y + size)],
            CUE,
            Stroke::NONE,
        ));
    }
    playhead(&p, rect, x(position));
}

pub fn preview(p: &Painter, rect: Rect, bins: &Arc<[[f32; 3]]>) {
    if let Some(p) = background(p, rect) {
        paint(&p, rect, bins, bins);
    }
}

// FrameCache evicts entries after a pass without use. The weak key prevents
// allocator address reuse without keeping the decoded samples alive.
struct Request<'a, T: ?Sized> {
    source: &'a Arc<T>,
    bins: &'a [[f32; 3]],
    rect: Rect,
}

impl<T: ?Sized> Hash for Request<'_, T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(Arc::as_ptr(self.source), state);
        let Rect { min, max } = self.rect;
        [min.x, min.y, max.x, max.y].map(f32::to_bits).hash(state);
    }
}

#[derive(Default)]
struct Build;

type Entry<T> = (Weak<T>, Rect, Shape);
impl<T: ?Sized> ComputerMut<&Request<'_, T>, Entry<T>> for Build {
    fn compute(&mut self, input: &Request<'_, T>) -> Entry<T> {
        (
            Arc::downgrade(input.source),
            input.rect,
            bars(input.rect, input.bins),
        )
    }
}

fn paint<T: ?Sized + Send + Sync + 'static>(
    p: &Painter,
    rect: Rect,
    source: &Arc<T>,
    bins: &[[f32; 3]],
) {
    if bins.is_empty() {
        return;
    }
    let input = Request { source, bins, rect };
    let (owner, area, shape) = p
        .ctx()
        .memory_mut(|m| m.caches.cache::<FrameCache<Entry<T>, Build>>().get(&input));
    // FrameCache uses only a hash. Never display another row on collision.
    if area == rect && std::ptr::eq(owner.as_ptr(), Arc::as_ptr(source)) {
        p.add(shape);
    } else {
        p.add(bars(rect, bins));
    }
}

fn bars(rect: Rect, bins: &[[f32; 3]]) -> Shape {
    let count = (rect.width().ceil() as usize).clamp(1, bins.len());
    let energy = |b: &[f32; 3]| b.iter().map(|v| v.powi(4)).sum::<f32>();
    let reference = bins.iter().map(energy).fold(0.04, f32::max).sqrt();
    column_shape(
        Lane {
            rect,
            vertical: false,
        },
        count,
        |i| {
            let slice = &bins[i * bins.len() / count..(i + 1) * bins.len() / count];
            // Undo the stored sqrt(RMS) compression before combining bins.
            let mut bands = [0.; 3];
            let mut peak = 0.0_f32;
            for bin in slice {
                peak = peak.max(energy(bin));
                for j in 0..3 {
                    bands[j] += bin[j].powi(4);
                }
            }
            let rms = (bands.iter().sum::<f32>() / slice.len() as f32).sqrt();
            let level = ((0.8 * rms + 0.2 * peak.sqrt()) / reference).min(1.);
            // Expand the small level differences in heavily limited tracks.
            let height = 0.84 * (0.18 * level + 0.82 * level.powf(2.4));
            (height, bands.map(f32::sqrt))
        },
    )
}

#[test]
fn preview_reuses_visible_geometry_and_invalidates_moved_or_replaced_rows() {
    use eframe::egui::{Context, LayerId, vec2};

    let ctx = Context::default();
    let draw = |rect: Rect, bins: &Arc<[[f32; 3]]>| {
        let output = ctx.run(Default::default(), |ctx| {
            preview(&ctx.layer_painter(LayerId::background()), rect, bins);
        });
        output
            .shapes
            .into_iter()
            .find_map(|item| match item.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap()
    };
    let bass: Arc<[[f32; 3]]> = Arc::from([[1., 0., 0.]; 8]);
    let high: Arc<[[f32; 3]]> = Arc::from([[0., 0., 1.]; 8]);
    let rect = Rect::from_min_size(pos2(12., 16.), vec2(8., 12.));
    let first = draw(rect, &bass);
    assert!(Arc::ptr_eq(&first, &draw(rect, &bass)));
    assert_eq!(Arc::strong_count(&bass), 1);
    let resized = rect.with_max_x(rect.right() + 20.);
    let next = draw(resized, &bass);
    assert_eq!(next.calc_bounds().right(), resized.right());
    let replacement = draw(resized, &high);
    assert_eq!(replacement.vertices.last().unwrap().color, HIGH);
    assert_eq!(Arc::weak_count(&bass), 0);
    let shifted = resized.translate(vec2(0., 18.));
    assert_eq!(
        draw(shifted, &high).calc_bounds().center().y,
        shifted.center().y
    );
}
