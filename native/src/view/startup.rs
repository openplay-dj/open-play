use super::*;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

pub(crate) struct Startup {
    pending: Vec<PathBuf>,
    copies: Vec<(PathBuf, String)>,
    selected: Option<usize>,
}

impl Studio {
    // The persistent profile is already claimed. Check before registering any
    // command-line music so it cannot hide evidence of an interrupted first save.
    pub(crate) fn launch(&mut self, paths: Vec<PathBuf>) {
        let copies = self.library.interrupted_saves();
        if copies.is_empty() {
            self.import(paths, true);
            return;
        }
        let copies = copies
            .into_iter()
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                let label = match path.metadata().and_then(|m| m.modified()) {
                    Ok(time) => {
                        let time = chrono::DateTime::<chrono::Local>::from(time);
                        format!("{} · {name}", time.format("%Y-%m-%d %H:%M"))
                    }
                    Err(_) => name.into_owned(),
                };
                (path, label)
            })
            .collect();
        self.startup = Some(Startup {
            pending: paths,
            copies,
            selected: None,
        });
    }
}

enum Action {
    Review(usize),
    Back,
    Restore,
    Fresh,
}

pub(super) fn show(ctx: &Context, app: &mut Studio) {
    app.tick();
    let startup = app.startup.as_ref().unwrap();
    let action = Modal::new(Id::new("interrupted-first-save"))
        .show(ctx, |ui| dialog(ui, app, startup))
        .inner;
    match action {
        Some(Action::Review(i)) => {
            let file = startup.copies[i].0.clone();
            app.startup.as_mut().unwrap().selected = Some(i);
            if let Err(error) = app.begin_backup_read(file) {
                app.backup_error = Some(error);
            }
        }
        Some(Action::Back) => {
            app.cancel_restore_backup();
            app.startup.as_mut().unwrap().selected = None;
            app.backup_error = None;
        }
        Some(choice @ (Action::Restore | Action::Fresh)) => {
            let result = if matches!(choice, Action::Restore) {
                app.apply_restore()
            } else {
                app.library.ensure_absent()
            };
            if let Err(error) = result {
                app.backup_error = Some(error);
                return;
            }
            let startup = app.startup.take().unwrap();
            app.backup_error = None;
            app.import(startup.pending, true);
            ctx.request_repaint();
        }
        None => {}
    }
}

fn dialog(ui: &mut Ui, app: &Studio, startup: &Startup) -> Option<Action> {
    ui.set_width(440.);
    ui.heading("Interrupted library save");
    ui.label("The main library is missing. Review an unfinished save or start fresh.");
    ui.label("Your music and the unfinished files stay in place.");
    ui.separator();
    if let Some(error) = &app.backup_error {
        ui.colored_label(GOLD, error);
    }
    if let Some(i) = startup.selected {
        ui.strong(startup.copies[i].1.as_str());
        if let Some((tracks, crates)) = app.restore_summary() {
            ui.label(format!("Tracks · {tracks}     Crates · {crates}"));
            ui.label("Restore this library? Decks will stay paused.");
        } else if app.reading_backup() {
            ui.label("Checking this save…");
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }
        return ui
            .horizontal(|ui| {
                if ui.button("Back").clicked() {
                    return Some(Action::Back);
                }
                if app.restore_summary().is_some() && ui.button("Recover library").clicked() {
                    return Some(Action::Restore);
                }
                None
            })
            .inner;
    }
    let mut action = None;
    let waiting = app.backup_status().is_some();
    if waiting {
        ui.ctx().request_repaint_after(Duration::from_millis(30));
    }
    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
        for (i, (_, label)) in startup.copies.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(!waiting, Button::new("Review")).clicked() {
                    action = Some(Action::Review(i));
                }
                ui.label(label);
            });
        }
    });
    ui.separator();
    if ui.button("Start fresh").clicked() {
        return Some(Action::Fresh);
    }
    action
}
