use super::*;
use crate::library::Row;
use std::sync::Arc;

#[derive(Clone)]
struct Draft {
    row: usize,
    original: Arc<Row>,
    values: [String; 4],
    extra: [String; 3],
    show_more: bool,
    key: String,
    rating: Option<u8>,
    focus_title: bool,
}

fn id() -> Id {
    Id::new("open-play track details")
}

pub(super) fn open(ui: &Ui, app: &Studio, row: usize) {
    let Some(original) = app.library.rows.get(row) else {
        return;
    };
    let tags = &original.tags;
    let draft = Draft {
        row,
        original: Arc::clone(original),
        values: [tags.title(), tags.artist(), tags.album(), &tags.comment].map(str::to_owned),
        extra: [
            tags.library_genre.clone(),
            tags.rating_emoji.clone(),
            tags.whitelabel.clone(),
        ],
        show_more: false,
        key: original.key.clone().unwrap_or_default(),
        rating: tags.rating,
        focus_title: true,
    };
    ui.ctx().data_mut(|d| d.insert_temp(id(), draft));
    ui.ctx().request_repaint();
}

pub(super) fn dialog(ui: &mut Ui, app: &mut Studio) -> bool {
    let ctx = ui.ctx();
    let Some(mut draft) = ctx.data(|d| d.get_temp::<Draft>(id())) else {
        return false;
    };
    let current = app.library.rows.get(draft.row);
    let stale = current.is_none_or(|r| {
        r.path != draft.original.path
            || r.pcm_sha256 != draft.original.pcm_sha256
            || r.tags != draft.original.tags
            || r.key != draft.original.key
            || r.manual_key != draft.original.manual_key
    });
    let can_edit_key = app.can_edit_key(draft.row);
    let modal = Modal::new(id()).show(ctx, |ui| {
        ui.set_width(380.);
        ui.horizontal(|ui| {
            if let Some(art) = &draft.original.tags.cover {
                let (rect, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                crate::view::artwork::paint(ui, art, rect);
            }
            ui.heading("Track details");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.toggle_value(&mut draft.show_more, "More tags");
            });
        });
        ui.add(Label::new(title(&draft.original.path)).truncate())
            .on_hover_text(draft.original.path.display().to_string());
        if let Some(row) = current {
            super::row::show_window(ui, row);
        }
        if let Some(level) = current.and_then(|row| row.level) {
            ui.small(crate::view::mixer::level_label(
                level.lufs,
                Some(level.peak),
            ));
        } else {
            ui.small("Loudness not measured · Library → Analyze…");
        }
        ui.small("Edits stay in your Open Play library. The music file stays unchanged.");
        ui.separator();
        if draft.show_more {
            extra_tags(ui, &mut draft);
        } else {
            for (i, label) in ["Title", "Artist", "Album", "Comment"]
                .into_iter()
                .enumerate()
            {
                let caption = ui.label(label);
                let input = ui
                    .add(
                        TextEdit::singleline(&mut draft.values[i])
                            .id(id().with(i))
                            .desired_width(f32::INFINITY)
                            .char_limit(513),
                    )
                    .labelled_by(caption.id);
                if i == 0 && draft.focus_title {
                    input.request_focus();
                    draft.focus_title = false;
                }
            }
            if ui
                .add_enabled(!draft.values[3].is_empty(), Button::new("Clear comment"))
                .clicked()
            {
                draft.values[3].clear();
            }
            ui.horizontal(|ui| {
                ui.label("Rating");
                ui.selectable_value(&mut draft.rating, None, "Unrated");
                for stars in 1..=5 {
                    ui.selectable_value(&mut draft.rating, Some(stars), format!("{stars}/5"));
                }
            });
            ui.horizontal(|ui| {
                let caption = ui.label("Musical key");
                ui.add_enabled(
                    can_edit_key,
                    TextEdit::singleline(&mut draft.key)
                        .id(id().with("key"))
                        .hint_text("C#m, 12A or 5m")
                        .char_limit(24)
                        .desired_width(140.),
                )
                .labelled_by(caption.id);
                if ui
                    .add_enabled(
                        can_edit_key && !draft.key.is_empty(),
                        Button::new("Clear key"),
                    )
                    .clicked()
                {
                    draft.key.clear();
                }
            });
        }
        let value = draft.key.trim();
        let key_changed = value != draft.original.key.as_deref().unwrap_or_default();
        let valid_key = !key_changed
            || (can_edit_key && (value.is_empty() || crate::key::Key::parse(value).is_some()));
        if !can_edit_key {
            ui.small("Unload the track and release its grid lock to edit the key.");
        } else if !valid_key {
            ui.colored_label(GOLD, "Use a named key, Camelot or Open Key.");
        } else if !value.is_empty() && (key_changed || draft.original.manual_key) {
            ui.small("Manual key. Clear it to enable detection again.");
        } else {
            ui.small("The next deck load can estimate an empty key.");
        }
        let valid = draft
            .values
            .iter()
            .chain(&draft.extra)
            .all(|v| crate::media::tags::Tags::valid_field(v));
        if stale {
            ui.colored_label(GOLD, "This track changed. Cancel and reopen its details.");
        } else if !valid {
            ui.colored_label(
                GOLD,
                "Use up to 512 characters per field without control characters.",
            );
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!stale && !draft.show_more, Button::new("Reset to embedded"))
                .clicked()
            {
                let t = &draft.original.tags;
                let [title, artist, album, _] = &mut draft.values;
                title.clone_from(&t.title);
                artist.clone_from(&t.artist);
                album.clone_from(&t.album);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = ui
                    .add_enabled(valid && valid_key && !stale, Button::new("Save"))
                    .clicked();
                (save, ui.button("Cancel").clicked())
            })
            .inner
        })
        .inner
    });
    let (save, cancel) = modal.inner;
    if save || cancel || modal.should_close() {
        ctx.data_mut(|d| {
            d.remove::<Draft>(id());
            d.remove::<text_edit::TextEditState>(id().with("key"));
            for i in 0..draft.extra.len() {
                d.remove::<text_edit::TextEditState>(id().with(("extra", i)));
            }
            // Undo in another track must never bring back this draft.
            for i in 0..draft.values.len() {
                d.remove::<text_edit::TextEditState>(id().with(i));
            }
        });
        if save {
            let row = app.library.edit_row(draft.row);
            let [title, artist, album, comment] = draft.values.map(|v| v.trim().to_owned());
            row.tags.set_edits([title, artist, album]);
            row.tags.comment = comment;
            [
                row.tags.library_genre,
                row.tags.rating_emoji,
                row.tags.whitelabel,
            ] = draft.extra.map(|v| v.trim().to_owned());
            row.tags.rating = draft.rating;
            let key = draft.key.trim();
            let changed = key != draft.original.key.as_deref().unwrap_or_default();
            if changed {
                row.key_window_seconds = None;
                row.manual_key = !key.is_empty();
                row.key = row.manual_key.then(|| key.to_owned());
            }
            if changed || row.tags != draft.original.tags {
                app.mark_row(draft.row, false);
            }
        }
        ctx.request_repaint();
    } else {
        ctx.data_mut(|d| d.insert_temp(id(), draft));
    }
    true
}

fn extra_tags(ui: &mut Ui, draft: &mut Draft) {
    let t = &draft.original.tags;
    let year = t.year.map(|year| year.to_string());
    ui.small(format!(
        "Added to library · {}",
        draft.original.added.as_deref().unwrap_or("Unknown")
    ));
    ui.strong("Embedded tags");
    Grid::new("source tags")
        .num_columns(2)
        .max_col_width(260.)
        .show(ui, |ui| {
            for (label, value) in [
                ("Genre", t.genre.as_str()),
                ("Year", year.as_deref().unwrap_or_default()),
                ("Label", &t.label),
                ("Grouping", &t.grouping),
                ("Composer", &t.composer),
                ("Remixer", &t.remixer),
            ] {
                ui.label(label);
                if value.is_empty() {
                    ui.weak("—");
                } else {
                    ui.add(Label::new(value).truncate()).on_hover_text(value);
                }
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong("Library notes");
    for (i, label) in ["Library genre", "Rating Emoji", "Whitelabel"]
        .into_iter()
        .enumerate()
    {
        let caption = ui.label(label);
        ui.add(
            TextEdit::singleline(&mut draft.extra[i])
                .hint_text(if i == 0 {
                    "Blank uses embedded genre"
                } else {
                    ""
                })
                .id(id().with(("extra", i)))
                .desired_width(f32::INFINITY)
                .char_limit(513),
        )
        .labelled_by(caption.id);
    }
}
