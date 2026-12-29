mod layout;
use super::*;
use crate::library::{Column, Columns, Row};
pub(super) use layout::Layout;
use layout::Sizing;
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
            Self::Genre => "GENRE",
            Self::Year => "YEAR",
            Self::Added => "ADDED",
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
            Self::Genre => (85. + size.extra, 61., 44.),
            Self::Year => (52., 42., 38.),
            Self::Added => (92., 82., 78.),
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
                row.base_bpm()
                    .map(|b| format!("{b:.2}"))
                    .unwrap_or_default()
                    .into(),
                if row.timing.fixed.is_some() || row.timing.detected_scale.is_some() {
                    ON
                } else {
                    INK
                },
            ),
            Self::Key => (row.key.as_deref().unwrap_or_default().into(), INK),
            Self::Length if row.seconds > 0. => (time(row.seconds).into(), SUB),
            Self::Length => ("".into(), SUB),
            Self::Artist => (row.tags.artist().into(), INK),
            Self::Album => (row.tags.album().into(), INK),
            Self::Comment => (row.tags.comment.trim().into(), INK),
            Self::Genre => (row.tags.genre().trim().into(), INK),
            Self::Year => (
                row.tags
                    .year
                    .map(|y| y.to_string())
                    .unwrap_or_default()
                    .into(),
                SUB,
            ),
            Self::Added => (row.added.as_deref().unwrap_or_default().into(), SUB),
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
        let window = match self {
            Self::Bpm => row.tempo_window_seconds,
            Self::Key => row.key_window_seconds,
            _ => None,
        };
        if let Some(s) = window {
            let mark = cell.left_bottom() + vec2(0., -5.);
            ui.painter()
                .line_segment([mark, mark + vec2(12., 0.)], Stroke::new(1.5, GOLD));
            ui.interact(
                cell,
                ui.id().with((&row.path, self.heading())),
                Sense::hover(),
            )
            .on_hover_text(format!("{} estimated from the first {s} s", self.heading()));
        }
        label(ui, cell.with_max_x(cell.right() - 5.), value, 13., color);
    }
}

pub(super) fn configure(ui: &mut Ui, app: &mut Studio, opener: &Response) -> bool {
    let id = opener.id.with("columns");
    if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default()) {
        return false;
    }
    let columns = &mut app.library.columns;
    let before = columns.clone();
    let mut show_waves = !app.library.hide_library_waves;
    let dialog = Modal::new(id).show(ui.ctx(), |ui| {
        ui.set_width(270.);
        ui.heading("Library columns");
        ui.checkbox(&mut show_waves, "Preview waveform");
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
                show_waves = true;
            }
            ui.button("Done").clicked()
        })
        .inner
    });
    if *columns != before || show_waves == app.library.hide_library_waves {
        app.library.track_sort = app
            .library
            .track_sort
            .filter(|(col, _)| columns.contains(*col));
        app.library.hide_library_waves = !show_waves;
        app.mark_settings_dirty();
        ui.ctx().request_repaint();
    }
    if dialog.inner || dialog.should_close() {
        ui.data_mut(|d| d.remove::<bool>(id));
        opener.request_focus();
    }
    true
}
