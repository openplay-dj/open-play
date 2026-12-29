use super::*;
use crate::view::browser::picker::{self, Kind};
mod duplicates;
#[cfg(test)]
mod tests;

pub(super) fn open(ui: &Ui, opener: Id) {
    ui.data_mut(|d| d.insert_temp::<Option<usize>>(opener.with("files"), None));
    ui.ctx().request_repaint();
}

pub(super) fn panel(ui: &Ui, app: &mut Studio, opener: &Response) -> bool {
    let id = opener.id.with("files");
    let Some(choice) = ui.data(|d| d.get_temp::<Option<usize>>(id)) else {
        return false;
    };
    let mut target = choice.unwrap_or_else(|| {
        ui.data(|d| d.get_temp::<crates::Browse>(ui.id().with("crate browser")))
            .map_or(0, |b| b.target)
    });
    let modal = Modal::new(id).show(ui.ctx(), |ui| {
        ui.set_width(500.);
        if duplicates::review(ui, app, id) {
            return false;
        }
        ui.heading("Files and playlists");
        ui.separator();
        ui.strong("Check library files");
        ui.label("Rescan checks saved paths and verifies returning audio. Use Retry to prepare a track without a saved fingerprint.");
        ui.label("Search a folder and its subfolders for missing originals. Only unique matches with identical decoded audio are offered. No files are copied or moved.");
        relocation(ui, app);
        ui.separator();
        ui.strong("Local playlists");
        ui.label("Import a UTF-8 M3U or M3U8 into a new crate. Each path appears once. Missing files stay listed. Export includes full paths in crate order, including any visible subcrate members.");
        let chosen = playlists(ui, app, &mut target);
        duplicates::button(ui, app, id);
        ui.separator();
        ui.button("Close").clicked() || chosen
    });
    if modal.inner || modal.should_close() {
        duplicates::clear(ui, id);
        ui.data_mut(|d| d.remove::<Option<usize>>(id));
        opener.request_focus();
    } else {
        ui.data_mut(|d| d.insert_temp(id, Some(target)));
    }
    true
}

fn export(app: &mut Studio, ctx: &Context, target: usize) -> bool {
    let rows = match app.playlist_rows(target) {
        Ok(rows) => rows,
        Err(error) => {
            app.message = error;
            return true;
        }
    };
    picker::request(app, ctx, Kind::ExportPlaylist, move |app, _, file| {
        if let Err(error) = app.export_playlist_rows(rows, file) {
            app.message = error;
        }
    })
}

fn playlists(ui: &mut Ui, app: &mut Studio, target: &mut usize) -> bool {
    ui.horizontal(|ui| {
        if ui.button("Import playlist…").clicked() {
            return picker::request(app, ui.ctx(), Kind::ImportPlaylist, |app, _, file| {
                app.import_playlist(file);
            });
        }
        let crates = app.library.crates();
        if crates.is_empty() {
            return false;
        }
        *target = (*target).min(crates.len() - 1);
        ComboBox::from_id_salt("export crate")
            .width(195.)
            .truncate()
            .selected_text(&crates[*target].name)
            .show_ui(ui, |ui| {
                for (i, c) in crates.iter().enumerate() {
                    ui.selectable_value(target, i, &c.name);
                }
            });
        ui.button("Export M3U8…").clicked() && export(app, ui.ctx(), *target)
    })
    .inner
}

fn locate(app: &mut Studio, ctx: &Context) {
    let revision = app.library.path_revision;
    picker::request(app, ctx, Kind::LocateFolder, move |app, _, path| {
        if app.library.path_revision != revision {
            app.relocation.status = "Library paths changed. Choose the search folder again.".into();
        } else if let Err(error) = app.find_moved(path) {
            app.relocation.status = error;
        }
    });
}

fn relocation(ui: &mut Ui, app: &mut Studio) {
    if app.relocation.running() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!(
                "{} · {} files checked",
                app.relocation.status,
                app.relocation.checked()
            ));
            if ui.button("Cancel").clicked() {
                app.relocation.cancel();
            }
        });
        ui.weak("You can close this panel while it runs. Cancel keeps links already applied.");
        return;
    }
    ui.add_enabled_ui(
        !app.picker.pending() && !app.library.rows.is_empty(),
        |ui| {
            ui.horizontal(|ui| {
                if ui.button("Rescan library").clicked()
                    && let Err(e) = app.rescan_library()
                {
                    app.relocation.status = e;
                }
                if ui.button("Search folder…").clicked() {
                    locate(app, ui.ctx());
                }
            });
        },
    );
    if !app.relocation.issues.is_empty() {
        let issues = &app.relocation.issues;
        ScrollArea::vertical()
            .id_salt("offline files")
            .max_height(105.)
            .show_rows(ui, 21., issues.len(), |ui, range| {
                for &(id, reason) in &issues[range] {
                    let path = &app.library.rows[id].path;
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let status = if app.failed.contains(&id) {
                        reason
                    } else {
                        "Recovered"
                    };
                    ui.add(Label::new(format!("{status} · {name}")).truncate())
                        .on_hover_text(path.display().to_string());
                }
            });
    }
    if !app.relocation.status.is_empty() {
        ui.label(&app.relocation.status);
    }
    let Some(report) = &mut app.relocation.report else {
        return;
    };
    if report.missing > report.matches.len() {
        ui.weak("For unmatched tracks, reconnect the drive or use Relink on a single row.");
    }
    if report.matches.is_empty() {
        return;
    }
    ScrollArea::vertical().max_height(155.).show_rows(
        ui,
        23.,
        report.matches.len(),
        |ui, range| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
            for i in range {
                let (_, old, new, _) = &report.matches[i];
                let line = format!("{} → {}", old.display(), new.display());
                let name = |p: &std::path::Path| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                };
                let mut selected = !report.excluded.contains(&i);
                let label = format!("{} → {}", name(old), name(new));
                if ui
                    .add(Checkbox::new(&mut selected, label))
                    .on_hover_text(line)
                    .changed()
                {
                    if selected {
                        report.excluded.remove(&i);
                    } else {
                        report.excluded.insert(i);
                    }
                }
            }
        },
    );
    let any = report.matches.len() > report.excluded.len();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(any, Button::new("Relink matched tracks"))
            .clicked()
        {
            if let Err(e) = app.apply_moves() {
                app.relocation.status = e;
            }
        } else if ui.button("Discard matches").clicked() {
            app.relocation = Default::default();
        }
    });
}
