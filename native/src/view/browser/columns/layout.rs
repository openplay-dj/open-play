use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Sizing {
    pub extra: f32,
    pub tight: bool,
    pub narrow: bool,
}

// Compute once per frame. The scrolling body and header must never choose
// different pages at a width boundary, even with a scrollbar present.
#[derive(Clone, Copy)]
pub(in crate::view::browser) struct Layout {
    fields: [Column; Column::OPTIONAL.len()],
    len: usize,
    slack: f32,
    size: Sizing,
    pub title: Rect,
    pub tabs: f32,
    pub compact: bool,
    paged: bool,
}

impl Layout {
    pub fn new(area: Rect, columns: &Columns) -> Self {
        Self::page(area, columns, false)
    }

    pub fn choose(ui: &mut Ui, area: Rect, columns: &Columns) -> Self {
        let first = Self::new(area, columns);
        if !first.paged {
            return first;
        }
        let id = ui.id().with("metadata page");
        let mut second = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
        let response = button(
            ui,
            r(first.title.left() + 48., area.top(), 46., area.height()),
            id,
            if second { "‹ 2/2" } else { "1/2 ›" },
            INK,
            CTRL,
        );
        let hint = if second {
            "Show first library columns"
        } else {
            "Show more library columns"
        };
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
        if response.on_hover_text(hint).clicked() {
            second = !second;
            ui.data_mut(|d| d.insert_temp(id, second));
            ui.ctx().request_repaint();
        }
        if second {
            Self::page(area, columns, true)
        } else {
            first
        }
    }

    fn page(area: Rect, columns: &Columns, second: bool) -> Self {
        let fields = columns.visible();
        let available = area.width() - 332. - 228.;
        let total = |fields: &[Column], size| fields.iter().map(|c| c.width(size)).sum::<f32>();
        let min = Sizing {
            narrow: true,
            tight: true,
            extra: 0.,
        };
        let paged = total(fields, min) > available - 56.;
        let (first, last) = if paged {
            fields.split_at(fields.len().div_ceil(2))
        } else {
            (fields, &[][..])
        };
        let visible = if paged && second { last } else { first };
        let widest = |size| total(first, size).max(total(last, size));
        let budget = available - if paged { 100. } else { 56. };
        let extra = if visible.len() >= 7 {
            let base = 1000. + 56. * (visible.len() - 7) as f32;
            ((area.width() - base) / 5.).clamp(-6., 108.)
        } else {
            ((area.width() - 970.) / 4.).clamp(0., 108.)
        };
        let mut size = Sizing {
            extra,
            ..Default::default()
        };
        size.tight = widest(size) > budget;
        size.narrow = size.tight && widest(size) > budget;
        let width = widest(size);
        let right = area.right() - 332. - width;
        let title = area.with_min_x(area.left() + 220.).with_max_x(right - 8.);
        let compact = paged || title.width() < 216.;
        let tabs = if compact {
            area.left() + 14.
        } else {
            right - 162.
        };
        let mut fields = [Column::Track; Column::OPTIONAL.len()];
        fields[..visible.len()].copy_from_slice(visible);
        Self {
            fields,
            len: visible.len(),
            slack: width - total(visible, size),
            title,
            size,
            tabs,
            compact,
            paged,
        }
    }

    pub fn at_row(self, row: Rect) -> Self {
        let title = Rect::from_x_y_ranges(self.title.x_range(), row.y_range());
        Self { title, ..self }
    }

    pub fn track_heading(&self) -> Rect {
        if self.paged {
            self.title.with_max_x(self.title.left() + 48.)
        } else if self.compact {
            self.title
        } else {
            self.title.with_max_x(self.tabs - 4.)
        }
    }

    pub fn shows(&self, field: Column) -> bool {
        self.fields[..self.len].contains(&field)
    }
    pub fn heading(&self, ui: &Ui, bounds: Rect, name: &str, descending: Option<bool>) {
        let font = if self.size.tight { 10. } else { 11. };
        let (caption, color) = match descending {
            Some(desc) if self.size.narrow || (self.paged && name == "TRACK") => {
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
        self.fields[..self.len]
            .iter()
            .enumerate()
            .map(move |(i, &col)| {
                let rect = r(
                    left,
                    self.title.top(),
                    col.width(self.size) + if i + 1 == self.len { self.slack } else { 0. },
                    self.title.height(),
                );
                left = rect.right();
                (col, rect)
            })
    }
}
