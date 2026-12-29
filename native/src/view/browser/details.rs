use super::*;
use crate::library::Row;
use std::sync::Arc;

#[derive(Clone)]
struct Draft {
    row: usize,
    original: Arc<Row>,
    values: [String; 4],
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
    });
    let modal = Modal::new(id()).show(ctx, |ui| {
        ui.set_width(380.);
        ui.horizontal(|ui| {
            if let Some(art) = &draft.original.tags.cover {
                let (rect, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                crate::view::artwork::paint(ui, art, rect);
            }
            ui.heading("Track details");
        });
        ui.add(Label::new(title(&draft.original.path)).truncate())
            .on_hover_text(draft.original.path.display().to_string());
        ui.small("Edits stay in your Open Play library. The music file stays unchanged.");
        ui.separator();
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
        let valid = draft
            .values
            .iter()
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
                .add_enabled(!stale, Button::new("Reset to embedded"))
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
                    .add_enabled(valid && !stale, Button::new("Save"))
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
            row.tags.rating = draft.rating;
            if row.tags != draft.original.tags {
                app.mark_dirty();
            }
        }
        ctx.request_repaint();
    } else {
        ctx.data_mut(|d| d.insert_temp(id(), draft));
    }
    true
}
