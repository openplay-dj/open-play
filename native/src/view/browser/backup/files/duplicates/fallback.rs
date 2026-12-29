use super::*;

#[derive(Clone, Copy, Default)]
pub(super) enum Step {
    #[default]
    List,
    Choose(usize),
    Confirm(usize, usize),
}

pub(super) fn show(ui: &mut Ui, app: &mut Studio, report: &Report, step: &mut Step) {
    let busy = app.relocation.running();
    if busy {
        ui.horizontal(|ui| {
            ui.spinner();
            if ui.button("Cancel check").clicked() {
                app.relocation.cancel();
            }
        });
    }
    if !app.relocation.status.is_empty() {
        ui.label(&app.relocation.status);
    }
    let ids = match *step {
        Step::List => {
            ui.label(
                "Choose a missing track, then a matching copy to use when the original is offline.",
            );
            &report.audio[..]
        }
        Step::Choose(i) => {
            location(ui, app, "Missing track", i);
            ui.label("Choose the copy to verify.");
            let Some(group) = group(report, &app.library.rows[i]) else {
                *step = Step::List;
                app.relocation.status = "Fingerprint changed. Reopen duplicate review.".into();
                return;
            };
            &report.audio[report.ranges[group - 1].clone()]
        }
        Step::Confirm(i, j) => {
            location(ui, app, "Missing track", i);
            location(ui, app, "Fallback", j);
            ui.label("Open Play will check that the original is missing and verify the copy’s audio. Both entries keep their own paths, cues, tags and crate positions.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    *step = Step::List;
                } else if ui
                    .add_enabled(!busy, Button::new("Confirm fallback"))
                    .clicked()
                {
                    match app.use_alternate(i, j) {
                        Ok(()) => *step = Step::List,
                        Err(e) => app.relocation.status = e,
                    }
                }
            });
            return;
        }
    };
    if ids.is_empty() {
        ui.label("No matching saved fingerprints.");
        return;
    }
    let owner = match *step {
        Step::Choose(i) => Some(i),
        _ => None,
    };
    let mut clicked = None;
    let height = 2. * ui.text_style_height(&TextStyle::Body) + ui.spacing().item_spacing.y;
    ScrollArea::vertical()
        .id_salt(("audio matches", owner))
        .max_height(240.)
        .show_rows(ui, height, ids.len(), |ui, range| {
            for &i in &ids[range] {
                let row = &app.library.rows[i];
                let Some(group) = group(report, row) else {
                    ui.label("Fingerprint changed. Reopen duplicate review.");
                    continue;
                };
                let n = i + 1;
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        let (caption, enabled) = match owner {
                            Some(o) if o == i => (format!("Original #{n}"), false),
                            Some(_) if row.alternate.is_some() => (format!("Linked #{n}"), false),
                            Some(_) => (format!("Choose #{n}"), true),
                            None if row.alternate.is_some() => (format!("Undo #{n}"), true),
                            None => (format!("Fallback for #{n}"), true),
                        };
                        if ui
                            .add_enabled(
                                enabled && !busy,
                                Button::new(caption).min_size(vec2(124., height)),
                            )
                            .clicked()
                        {
                            clicked = Some(i);
                        }
                        ui.vertical(|ui| {
                            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                            let name = table::track_name(row);
                            let prefix = match row.alternate {
                                Some(j) => format!("Fallback #{}", j + 1),
                                None => format!("Audio {group}"),
                            };
                            ui.label(format!("{prefix} · {name}"))
                                .on_hover_text(name.as_ref());
                            let path = row.path.to_string_lossy();
                            ui.weak(&*path).on_hover_text(&*path);
                        });
                    });
                });
            }
        });
    if owner.is_some() && ui.button("Cancel").clicked() {
        *step = Step::List;
    } else if let Some(i) = clicked {
        if let Some(o) = owner {
            *step = Step::Confirm(o, i);
        } else if app.library.rows[i].alternate.is_some() {
            if let Err(e) = app.undo_alternate(i) {
                app.relocation.status = e;
            }
        } else {
            *step = Step::Choose(i);
        }
    }
}

fn group(report: &Report, row: &Row) -> Option<usize> {
    report.group.get(&row.pcm_sha256?).copied()
}

fn location(ui: &mut Ui, app: &Studio, label: &str, index: usize) {
    let row = &app.library.rows[index];
    ui.strong(format!(
        "{label} #{} · {}",
        index + 1,
        table::track_name(row)
    ));
    ui.label(row.path.to_string_lossy().as_ref());
}
