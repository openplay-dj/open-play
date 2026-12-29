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
        }
    }

    fn width(self, extra: f32, tight: bool) -> f32 {
        if tight {
            return match self {
                Self::Track => unreachable!("title takes the remaining width"),
                Self::Bpm => 48.,
                Self::Key => 36.,
                Self::Length => 53.,
                Self::Artist => 44.,
                Self::Album => 45.,
                Self::Plays => 42.,
                Self::Type => 40.,
                Self::Rating => 46.,
            };
        }
        match self {
            Self::Track => unreachable!("title takes the remaining width"),
            Self::Bpm => 58. + extra.min(10.),
            Self::Key => 46. + extra.min(12.),
            Self::Length => 64. + extra.min(4.),
            Self::Artist | Self::Album => 58. + extra,
            Self::Plays => 52.,
            Self::Type => 46.,
            Self::Rating => 56.,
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

// Headers and rows use the same boundaries. Tabs can sit over the preview
// instead of squeezing the title when all optional fields are requested.
pub(super) struct Layout<'a> {
    fields: &'a [Column],
    extra: f32,
    pub title: Rect,
    pub tabs: f32,
    pub compact: bool,
    pub tight: bool,
}

impl<'a> Layout<'a> {
    pub fn new(area: Rect, columns: &'a Columns) -> Self {
        let fields = columns.visible();
        // Preserve the full waveform, a readable title and all deck buttons
        // even at minimum window width with every column selected.
        let extra = if fields.len() >= 7 {
            let base = if fields.len() == 8 { 1056. } else { 1000. };
            ((area.width() - base) / 5.).clamp(-6., 108.)
        } else {
            ((area.width() - 970.) / 4.).clamp(0., 108.)
        };
        let total = |tight| fields.iter().map(|c| c.width(extra, tight)).sum::<f32>();
        let tight = area.width() - 332. - 228. - total(false) < 56.;
        let width = total(tight);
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
            extra,
            tabs,
            compact,
            tight,
        }
    }

    pub fn cells(&self) -> impl Iterator<Item = (Column, Rect)> + '_ {
        let mut left = self.title.right() + 8.;
        self.fields.iter().map(move |&col| {
            let rect = r(
                left,
                self.title.top(),
                col.width(self.extra, self.tight),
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
