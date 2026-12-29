use super::*;
use crate::library::{Library, Row};
use std::{borrow::Cow, cmp::Ordering, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Column {
    Track,
    Bpm,
    Key,
    Length,
}

#[derive(Clone, PartialEq)]
struct Query {
    generation: u64,
    scope: Option<usize>,
    search: String,
    sort: Option<(Column, bool)>,
}

#[derive(Clone)]
pub(super) struct Results {
    query: Query,
    rows: Rows,
}

// The default view follows append-only library indices, even while a batch grows.
#[derive(Clone)]
pub(super) enum Rows {
    All(usize),
    Ordered(Arc<[usize]>),
}

impl Rows {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::All(count) => *count,
            Self::Ordered(ids) => ids.len(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn row(&self, index: usize) -> usize {
        match self {
            Self::All(_) => index,
            Self::Ordered(ids) => ids[index],
        }
    }
}

pub(super) fn track_name(row: &Row) -> Cow<'_, str> {
    if row.tags.title.is_empty() {
        row.path.file_stem().unwrap_or_default().to_string_lossy()
    } else {
        Cow::Borrowed(&row.tags.title)
    }
}

fn matches(row: &Row, words: &[&str]) -> bool {
    let haystack = format!(
        "{} {} {} {} {}",
        row.tags.title,
        row.tags.artist,
        row.tags.album,
        row.key.as_deref().unwrap_or_default(),
        title(&row.path)
    )
    .to_lowercase();
    words.iter().all(|&word| haystack.contains(word))
}

fn compare<T: PartialOrd>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    // Unanalyzed tracks stay below known values in either direction.
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if descending { order.reverse() } else { order }
        }
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        _ => Ordering::Equal,
    }
}

impl Query {
    fn rows(&self, library: &Library) -> Rows {
        if self.scope.is_none() && self.search.is_empty() && self.sort.is_none() {
            Rows::All(library.rows.len())
        } else {
            Rows::Ordered(self.run(library).into())
        }
    }

    fn run(&self, library: &Library) -> Vec<usize> {
        let rows = &library.rows;
        let mut ids = self
            .scope
            .and_then(|i| library.crates().get(i))
            .map_or_else(|| (0..rows.len()).collect(), |c| c.tracks.clone());
        if !self.search.is_empty() {
            let words: Vec<_> = self.search.split_whitespace().collect();
            ids.retain(|&i| matches(&rows[i], &words));
        }
        let Some((column, descending)) = self.sort else {
            return ids;
        };
        let track = |&i: &usize| track_name(&rows[i]).to_lowercase();
        let bpm = |i: usize| rows[i].timing.fixed.or(rows[i].bpm);
        let length = |i: usize| (rows[i].seconds > 0.).then_some(rows[i].seconds);
        match column {
            Column::Track if descending => ids.sort_by_cached_key(|i| std::cmp::Reverse(track(i))),
            Column::Track => ids.sort_by_cached_key(track),
            Column::Bpm => ids.sort_by(|&a, &b| compare(bpm(a), bpm(b), descending)),
            Column::Length => ids.sort_by(|&a, &b| compare(length(a), length(b), descending)),
            Column::Key => ids.sort_by(|&a, &b| {
                compare(rows[a].key.as_deref(), rows[b].key.as_deref(), descending)
            }),
        }
        ids
    }
}

pub(super) fn header(ui: &mut Ui, rect: Rect, app: &Studio, scope: Option<usize>) -> Rows {
    let id = ui.id().with("library results");
    let stored = ui.data(|data| data.get_temp::<Results>(id));
    let mut sort = stored.as_ref().and_then(|last| last.query.sort);
    let end = rect.right();
    let x = rect.left() + 14.;
    let y = rect.center().y;
    ui.painter().rect_filled(rect, 0., PANEL);
    text(ui, pos2(x, y), Align2::LEFT_CENTER, "PREVIEW", 11., SUB);
    if !app.library.crates().is_empty() {
        text(
            ui,
            pos2(end - 322., y),
            Align2::LEFT_CENTER,
            "CRATE",
            11.,
            SUB,
        );
    }
    text(
        ui,
        pos2(end - 96., y),
        Align2::LEFT_CENTER,
        "LOAD DECK",
        11.,
        SUB,
    );
    if sort.is_some()
        && button(
            ui,
            r(x + 87., rect.top(), 102., 24.),
            "reset order",
            "Reset sort",
            ON,
            CTRL,
        )
        .clicked()
    {
        sort = None;
    }
    for (col, name, left, width) in [
        (Column::Track, "TRACK", x + 206., end - x - 736.),
        (Column::Bpm, "BPM", end - 526., 66.),
        (Column::Key, "KEY", end - 458., 56.),
        (Column::Length, "LENGTH", end - 400., 66.),
    ] {
        let cell = r(left - 4., rect.top(), width, 24.);
        let response = ui.interact(cell, id.with(col), Sense::click());
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, format!("Sort by {name}"))
        });
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(cell, 2., HOVER);
        }
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Sort ascending, descending, then reset")
            .clicked()
        {
            sort = match sort {
                Some((c, false)) if c == col => Some((col, true)),
                Some((c, true)) if c == col => None,
                _ => Some((col, false)),
            };
        }
        let (caption, color) = match sort {
            Some((c, desc)) if c == col => (format!("{name} {}", if desc { "↓" } else { "↑" }), ON),
            _ => (name.to_string(), SUB),
        };
        text(ui, pos2(left, y), Align2::LEFT_CENTER, caption, 11., color);
    }
    let query = Query {
        generation: app.generation,
        scope,
        search: app.search.trim().to_lowercase(),
        sort,
    };
    if let Some(last) = stored
        && last.query == query
    {
        return last.rows;
    }
    let rows = query.rows(&app.library);
    ui.data_mut(|data| {
        data.insert_temp(
            id,
            Results {
                query,
                rows: rows.clone(),
            },
        )
    });
    rows
}

pub(super) fn search(ui: &mut Ui, query: &mut String, end: f32, y: f32) {
    ui.put(
        r(end - 264., y + 10., 217., 26.),
        TextEdit::singleline(query)
            .id_salt("library search")
            .hint_text("Search title, artist, album, key")
            .desired_width(205.),
    );
    if !query.is_empty()
        && button(
            ui,
            r(end - 42., y + 10., 26., 26.),
            "clear search",
            "×",
            INK,
            CTRL,
        )
        .on_hover_text("Clear search")
        .clicked()
    {
        query.clear();
    }
}

#[test]
fn sorted_search_keeps_crate_ids_and_uses_the_displayed_bpm() {
    let mut lib = Library::open(None).unwrap();
    let set = lib.create_crate("Opening").unwrap();
    for name in ["one", "two", "three", "four"] {
        lib.add(name.into());
    }
    for id in [3, 1, 0] {
        lib.toggle_member(set, id).unwrap();
    }
    lib.edit_row(0).bpm = Some(140.);
    lib.edit_row(1).bpm = Some(105.);
    lib.edit_row(1).timing.fixed = Some(150.);
    lib.edit_row(1).tags.artist = "Música".into();
    lib.edit_row(1).tags.album = "Night".into();
    lib.edit_row(1).key = Some("C#m".into());
    let mut query = Query {
        generation: 0,
        scope: Some(set),
        search: String::new(),
        sort: Some((Column::Bpm, false)),
    };
    assert_eq!(query.run(&lib), [0, 1, 3]);
    query.sort = Some((Column::Bpm, true));
    assert_eq!(query.run(&lib), [1, 0, 3]);
    query.sort = None;
    assert_eq!(query.run(&lib), [3, 1, 0]);
    query.search = "c#m música night two".into();
    assert_eq!(query.run(&lib), [1]);
}

#[test]
fn unfiltered_batches_use_only_the_current_count() {
    let mut library = Library::open(None).unwrap();
    let query = Query {
        generation: 0,
        scope: None,
        search: String::new(),
        sort: None,
    };
    assert!(query.rows(&library).is_empty());
    for name in ["one", "two", "three"] {
        let index = library.add(name.into());
        let view = query.rows(&library);
        assert!(matches!(view, Rows::All(_)));
        assert_eq!(view.row(view.len() - 1), index);
    }
    let sorted = Query {
        sort: Some((Column::Track, false)),
        ..query
    }
    .rows(&library);
    assert_eq!(sorted.row(1), 2);
}
