use crate::media::Track;
use eframe::egui::{Color32, Mesh, Painter, Rect, Shape, Stroke, pos2};

mod cache;
mod overview;
mod scroll;
pub use cache::Detail;
pub use overview::{overview, preview};
pub use scroll::Scroll;

/// The source clock always advances rightward or downward within this rectangle.
#[derive(Clone, Copy, PartialEq)]
pub struct Lane {
    pub rect: Rect,
    pub vertical: bool,
}

impl Lane {
    pub fn along(self) -> f32 {
        if self.vertical {
            self.rect.height()
        } else {
            self.rect.width()
        }
    }

    fn point(self, time: f32, amplitude: f32) -> eframe::egui::Pos2 {
        if self.vertical {
            pos2(amplitude, time)
        } else {
            pos2(time, amplitude)
        }
    }
}

const BASS: Color32 = Color32::from_rgb(243, 68, 69);
const MID: Color32 = Color32::from_rgb(255, 176, 68);
const HIGH: Color32 = Color32::from_rgb(52, 201, 247);
const CUE: Color32 = Color32::from_rgb(255, 216, 97);

fn background(p: &Painter, rect: Rect) -> Option<Painter> {
    if !rect.is_positive() || !rect.is_finite() || !p.clip_rect().intersects(rect) {
        return None;
    }
    let p = p.with_clip_rect(rect);
    p.rect_filled(rect, 0., Color32::BLACK);
    Some(p)
}

fn column_shape(lane: Lane, count: usize, mut read: impl FnMut(usize) -> (f32, [f32; 3])) -> Shape {
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(count * 12);
    mesh.reserve_triangles(count * 6);
    let rect = lane.rect;
    let (origin, center, cross) = if lane.vertical {
        (rect.top(), rect.center().x, rect.width())
    } else {
        (rect.left(), rect.center().y, rect.height())
    };
    let step = lane.along() / count as f32;
    for i in 0..count {
        let (height, [lo, mid, hi]) = read(i);
        let total = lo + mid + hi;
        if total <= 0. || height <= 0. {
            continue;
        }
        let time = origin + i as f32 * step;
        let h = height.min(1.) * cross * 0.48;
        // Nested envelopes keep the full amplitude visible even at library-row size.
        for (band, color) in [(total, BASS), (mid + hi, MID), (hi, HIGH)] {
            if band > 0. {
                let extent = h * (band / total);
                let bar = Rect::from_min_max(
                    lane.point(time, center - extent),
                    lane.point(time + step, center + extent),
                );
                mesh.add_colored_rect(bar, color);
            }
        }
    }
    if mesh.vertices.is_empty() {
        Shape::Noop
    } else {
        Shape::mesh(mesh)
    }
}

fn playhead(p: &Painter, rect: Rect, x: f32) {
    p.vline(x, rect.y_range(), (3., Color32::BLACK));
    p.vline(x, rect.y_range(), (1.5, Color32::WHITE));
}
