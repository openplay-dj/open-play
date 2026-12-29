use crate::media::artwork::{Cover, SIDE};
use eframe::egui::*;
use std::collections::VecDeque;
use std::sync::Arc;

// Keep GPU resources on the UI side. The same track may appear on four decks,
// in multiple history rows and in a tooltip at the same time.
#[derive(Clone, Default)]
struct Cache(VecDeque<(Cover, TextureHandle)>);

pub fn paint(ui: &Ui, cover: &Cover, rect: Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let id = Id::new("cover textures");
    let known = ui.data_mut(|d| {
        let cache = &mut d.get_temp_mut_or_default::<Cache>(id).0;
        let i = cache
            .iter()
            .position(|(key, _)| Arc::ptr_eq(&key.0, &cover.0))?;
        let entry = cache.remove(i)?;
        let texture = entry.1.id();
        cache.push_front(entry);
        Some(texture)
    });
    let texture = known.unwrap_or_else(|| {
        let image = ColorImage::from_rgb([SIDE, SIDE], &cover.0);
        let handle = ui
            .ctx()
            .load_texture("embedded cover", image, TextureOptions::LINEAR);
        let texture = handle.id();
        ui.data_mut(|d| {
            let cache = &mut d.get_temp_mut_or_default::<Cache>(id).0;
            cache.push_front((cover.clone(), handle));
            cache.truncate(96);
        });
        texture
    });
    ui.painter().image(
        texture,
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}
