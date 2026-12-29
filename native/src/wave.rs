use crate::media::Track;
use eframe::egui::{Color32, Mesh, Painter, Rect, Shape, Stroke, pos2};

mod cache;
mod overview;
mod scroll;
pub use cache::Detail;
pub use overview::{overview, preview};
pub use scroll::Scroll;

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

fn columns(p: &Painter, rect: Rect, count: usize, read: impl FnMut(usize) -> (f32, [f32; 3])) {
    p.add(column_shape(rect, count, read));
}

fn column_shape(rect: Rect, count: usize, mut read: impl FnMut(usize) -> (f32, [f32; 3])) -> Shape {
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(count * 12);
    mesh.reserve_triangles(count * 6);
    let center = rect.center().y;
    let dx = rect.width() / count as f32;
    for i in 0..count {
        let (height, [lo, mid, hi]) = read(i);
        let total = lo + mid + hi;
        if total <= 0. || height <= 0. {
            continue;
        }
        let x = rect.left() + i as f32 * dx;
        let h = height.min(1.) * rect.height() * 0.48;
        // Nested envelopes keep the full amplitude visible even at library-row size.
        for (band, color) in [(total, BASS), (mid + hi, MID), (hi, HIGH)] {
            if band > 0. {
                let extent = h * (band / total);
                let bar =
                    Rect::from_min_max(pos2(x, center - extent), pos2(x + dx, center + extent));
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
