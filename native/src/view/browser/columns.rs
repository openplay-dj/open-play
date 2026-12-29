use super::*;
use crate::library::{Column, Columns, Row};
use std::borrow::Cow;

impl Column {
    pub(super) fn heading(self) -> &'static str {
        match self {
            Self::Track => "TRACK",
            Self::Bpm => "BPM",
            Self::Key => "KEY",
            Self::Length => "LENGTH",
            Self::Artist => "ARTIST",
            Self::Album => "ALBUM",
            Self::Plays => "PLAYS",
            Self::Type => "TYPE",
            Self::Rating => "RATING",
            Self::Comment => "COMMENT",
        }
    }

    fn width(self, size: Sizing) -> f32 {
        // At the minimum width an inline sort arrow no longer fits. Reserve
        // space for the label alone and draw the indicator below it.
        let (normal, tight, narrow) = match self {
            Self::Track => unreachable!("title takes the remaining width"),
            Self::Bpm => (58. + size.extra.min(10.), 48., 46.),
            Self::Key => (46. + size.extra.min(12.), 36., 28.),
            Self::Length => (64. + size.extra.min(4.), 53., 44.),
            Self::Artist => (58. + size.extra, 44., 37.),
            Self::Album => (58. + size.extra, 45., 38.),
            Self::Plays => (52., 42., 34.),
            Self::Type => (46., 40., 30.),
            Self::Rating => (56., 46., 40.),
            Self::Comment => (86. + size.extra, 62., 57.),
        };
        if size.narrow {
            narrow
        } else if size.tight {
            tight
        } else {
            normal
        }
    }

    pub(super) fn paint(self, ui: &Ui, cell: Rect, row: &Row) {
        let (value, color): (Cow<'_, str>, _) = match self {
            Self::Track => return,
            Self::Bpm => (
                row.timing
                    .fixed
                    .or(row.bpm)
                    .map(|b| format!("{b:.2}"))
                    .unwrap_or_default()
                    .into(),
                if row.timing.fixed.is_some() { ON } else { INK },
            ),
            Self::Key => (row.key.as_deref().unwrap_or_default().into(), INK),
            Self::Length if row.seconds > 0. => (time(row.seconds).into(), SUB),
            Self::Length => ("".into(), SUB),
            Self::Artist => (row.tags.artist().into(), INK),
            Self::Album => (row.tags.album().into(), INK),
            Self::Comment => (row.tags.comment.trim().into(), INK),
            Self::Plays => (row.plays.to_string().into(), SUB),
            Self::Rating => match row.tags.rating {
                Some(stars) => (format!("{stars}/5").into(), GOLD),
                None => ("".into(), SUB),
            },
            Self::Type => (
                table::file_type(row)
                    .unwrap_or_default()
                    .to_ascii_uppercase()
                    .into(),
                SUB,
            ),
        };
        let (value, color) = if value.is_empty() {
            ("—", SUB)
        } else {
            (value.as_ref(), color)
        };
        label(ui, cell.with_max_x(cell.right() - 5.), value, 13., color);
    }
}

#[derive(Clone, Copy, Default)]
struct Sizing {
    extra: f32,
    tight: bool,
    narrow: bool,
}

// Headers and rows use the same boundaries. Tabs can sit over the preview
// instead of squeezing the title when all optional fields are requested.
pub(super) struct Layout<'a> {
    fields: &'a [Column],
    size: Sizing,
    pub title: Rect,
    pub tabs: f32,
    pub compact: bool,
}

impl<'a> Layout<'a> {
    pub fn new(area: Rect, columns: &'a Columns) -> Self {
        let fields = columns.visible();
        // Preserve the full waveform, a readable title and all deck buttons
        // even at minimum window width with every column selected.
        let extra = if fields.len() >= 7 {
            let base = 1000. + 56. * (fields.len() - 7) as f32;
            ((area.width() - base) / 5.).clamp(-6., 108.)
        } else {
            ((area.width() - 970.) / 4.).clamp(0., 108.)
        };
        let total = |size| fields.iter().map(|c| c.width(size)).sum::<f32>();
        let available = area.width() - 332. - 228. - 56.;
        let mut size = Sizing {
            extra,
            ..Default::default()
        };
        size.tight = total(size) > available;
        size.narrow = size.tight && total(size) > available;
        let width = total(size);
        let right = area.right() - 332. - width;
        let title = area.with_min_x(area.left() + 220.).with_max_x(right - 8.);
        let compact = title.width() < 216.;
        let tabs = if compact {
            area.left() + 14.
        } else {
            right - 162.
        };
        Self {
            fields,
            title,
            size,
            tabs,
            compact,
        }
    }

    pub fn heading(&self, ui: &Ui, bounds: Rect, name: &str, descending: Option<bool>) {
        let font = if self.size.tight { 10. } else { 11. };
        let (caption, color) = match descending {
            Some(desc) if self.size.narrow => {
                let pos = bounds.center_bottom() - vec2(0., 4.);
                let delta = if desc { 2. } else { -2. };
                let points = vec![
                    pos + vec2(-4., -delta),
                    pos + vec2(4., -delta),
                    pos + vec2(0., delta),
                ];
                ui.painter()
                    .add(Shape::convex_polygon(points, ON, Stroke::NONE));
                (name.into(), ON)
            }
            Some(desc) => (format!("{name} {}", if desc { "↓" } else { "↑" }), ON),
            None => (name.to_owned(), SUB),
        };
        text(
            ui,
            bounds.left_center(),
            Align2::LEFT_CENTER,
            caption,
            font,
            color,
        );
    }

    pub fn cells(&self) -> impl Iterator<Item = (Column, Rect)> + '_ {
        let mut left = self.title.right() + 8.;
        self.fields.iter().map(move |&col| {
            let rect = r(
                left,
                self.title.top(),
                col.width(self.size),
                self.title.height(),
            );
            left = rect.right();
            (col, rect)
        })
    }
}

pub(super) fn configure(ui: &mut Ui, app: &mut Studio, opener: &Response) -> bool {
    let id = opener.id.with("columns");
    if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default()) {
        return false;
    }
    let columns = &mut app.library.columns;
    let before = columns.clone();
    let dialog = Modal::new(id).show(ui.ctx(), |ui| {
        ui.set_width(270.);
        ui.heading("Library columns");
        ui.label("The waveform and track title stay visible.");
        ui.separator();
        let order = before.visible().iter().copied().chain(
            Column::OPTIONAL
                .into_iter()
                .filter(|&c| !before.contains(c)),
        );
        for (i, col) in order.enumerate() {
            ui.push_id(col, |ui| {
                ui.horizontal(|ui| {
                    let mut shown = before.contains(col);
                    let name = col.heading();
                    if ui
                        .add_sized([138., 26.], Checkbox::new(&mut shown, name))
                        .changed()
                    {
                        columns.set_visible(col, shown);
                    }
                    if before.contains(col) {
                        for (step, enabled, direction) in [
                            (-1, i > 0, "Left"),
                            (1, i + 1 < before.visible().len(), "Right"),
                        ] {
                            if ui
                                .add_enabled(
                                    enabled,
                                    Button::new(direction).min_size(vec2(54., 24.)),
                                )
                                .on_hover_text(format!("Move {name} {direction}"))
                                .clicked()
                            {
                                columns.move_by(col, step);
                            }
                        }
                    }
                })
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Restore defaults").clicked() {
                *columns = Columns::default();
            }
            ui.button("Done").clicked()
        })
        .inner
    });
    if *columns != before {
        app.mark_settings_dirty();
        ui.ctx().request_repaint();
    }
    if dialog.inner || dialog.should_close() {
        ui.data_mut(|d| d.remove::<bool>(id));
        opener.request_focus();
    }
    true
}
