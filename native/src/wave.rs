use crate::media::Track;
use eframe::egui::{Color32, Mesh, Painter, Rect, Shape, Stroke, pos2};
use std::f32::consts::TAU;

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

fn columns(p: &Painter, rect: Rect, count: usize, mut read: impl FnMut(usize) -> (f32, [f32; 3])) {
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
    if !mesh.vertices.is_empty() {
        p.add(Shape::mesh(mesh));
    }
}

fn playhead(p: &Painter, rect: Rect, x: f32) {
    p.vline(x, rect.y_range(), (3., Color32::BLACK));
    p.vline(x, rect.y_range(), (1.5, Color32::WHITE));
}

pub fn overview(
    p: &Painter,
    rect: Rect,
    bins: &[[f32; 3]],
    position: Option<f64>,
    cue: Option<f64>,
) {
    let Some(p) = background(p, rect) else { return };
    if !bins.is_empty() {
        let count = (rect.width().ceil() as usize).clamp(1, bins.len());
        let energy = |b: &[f32; 3]| b.iter().map(|v| v.powi(4)).sum::<f32>();
        let reference = bins.iter().map(energy).fold(0.04, f32::max).sqrt();
        columns(&p, rect, count, |i| {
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
        });
    }
    let x = |fraction: f64| rect.left() + rect.width() * fraction.clamp(0., 1.) as f32;
    if let Some(cue) = cue {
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
    if let Some(position) = position {
        playhead(&p, rect, x(position));
    }
}

pub fn detail(p: &Painter, rect: Rect, track: &Track, position: f64, rate: f64, seconds: f64) {
    let Some(p) = background(p, rect) else { return };
    let span = seconds * rate * track.rate as f64;
    if !track.samples.is_empty() && span.is_finite() && span > 0. && position.is_finite() {
        // At extreme zoom a frame spans several pixels. Keep adjacent columns contiguous.
        let max_columns = (span.floor() as usize).clamp(1, 2048);
        let count = ((rect.width() * p.pixels_per_point()).ceil() as usize).clamp(1, max_columns);
        let step = span / count as f64;
        let frame = |i: usize| {
            let time = position + (i as f64 - count as f64 * 0.5) * step;
            (time.ceil() as usize).min(track.samples.len())
        };
        let [bass, treble] = [200., 2500.].map(|hz| 1. - (-TAU * hz / track.rate as f32).exp());
        let mut low = [0.; 2];
        let mut upper = [0.; 2];
        // Warm the same two poles used by media's overview to avoid a false leading edge.
        let start = frame(0);
        for sample in &track.samples[start.saturating_sub(track.rate as usize / 100)..start] {
            for ch in 0..2 {
                low[ch] += bass * (sample[ch] - low[ch]);
                upper[ch] += treble * (sample[ch] - upper[ch]);
            }
        }
        columns(&p, rect, count, |i| {
            let samples = &track.samples[frame(i)..frame(i + 1)];
            if samples.is_empty() {
                return (0., [0.; 3]);
            }
            let mut peak = 0.0_f32;
            let mut energy = 0.;
            let mut bands = [0.; 3];
            for sample in samples {
                for ch in 0..2 {
                    let x = sample[ch].clamp(-1., 1.);
                    peak = peak.max(x.abs());
                    energy += x * x;
                    low[ch] += bass * (x - low[ch]);
                    upper[ch] += treble * (x - upper[ch]);
                    bands[0] += low[ch] * low[ch];
                    bands[1] += (upper[ch] - low[ch]).powi(2);
                    bands[2] += (x - upper[ch]).powi(2);
                }
            }
            if peak == 0. {
                low = [0.; 2];
                upper = [0.; 2];
                return (0., [0.; 3]);
            }
            let rms = (energy / (2 * samples.len()) as f32).sqrt();
            (0.65 * peak + 0.35 * rms.sqrt(), bands.map(f32::sqrt))
        });
    }
    playhead(&p, rect, rect.center().x);
}
