use super::*;
mod files;
mod midi;
use std::time::{SystemTime, UNIX_EPOCH};

fn picker() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Open Play library", &["json"])
}

fn choose(ui: &mut Ui, app: &mut Studio, opener: Id) -> Result<(), String> {
    ui.set_width(245.);
    if ui.button("Files and playlists…").clicked() {
        files::open(ui, opener);
        ui.close();
    }
    if ui.button("MIDI controls…").clicked() {
        midi::open(ui, opener);
        ui.close();
    }
    if ui.button("New smart crate…").clicked() {
        crates::smart::open(ui, None);
        ui.close();
    }
    if ui
        .add_enabled(!app.analyzing(), Button::new("Analyze…"))
        .on_disabled_hover_text("Wait for the current analysis to finish.")
        .clicked()
    {
        analysis::open(ui, opener);
        ui.close();
    }
    if ui
        .checkbox(
            &mut app.library.import_analysis.enabled,
            "Analyze on import",
        )
        .on_hover_text("Prepare waveform previews either way. Deck loads always use full analysis.")
        .changed()
    {
        app.mark_settings_dirty();
    }
    if ui.button("Columns…").clicked() {
        ui.data_mut(|d| d.insert_temp(opener.with("columns"), true));
        ui.close();
        ui.ctx().request_repaint();
    }
    if app.preparing() {
        if ui
            .button("Cancel preparation")
            .on_hover_text("Keep all tracks and completed previews. Deck loads continue.")
            .clicked()
        {
            app.cancel_preparation();
            ui.close();
        }
    } else if !app.library.rows.is_empty()
        && ui
            .push_id("resume previews", |ui| {
                ui.button("Prepare missing previews").on_hover_text(
                    "Read only registered files without previews. Reconnect external drives first.",
                )
            })
            .inner
            .clicked()
    {
        app.prepare_missing();
        ui.close();
    }
    if ui.checkbox(&mut app.library.play_from_first_cue, "Play from First Cue Point")
        .on_hover_text("Load at the first saved hot cue in pad order. Restored decks keep their saved positions.")
        .changed() {
        app.mark_settings_dirty();
    }
    if ui.checkbox(&mut app.library.bar_sync, "Align Sync to bars")
        .on_hover_text("On the next Sync or armed launch, match the same beat of a four-beat bar. Set both grid downbeats first. Short loops match tempo only.")
        .changed() {
        app.audio.edit(|e| e.bar_sync = app.library.bar_sync);
        app.mark_settings_dirty();
    }
    if ui.checkbox(&mut app.library.maintain_sync_on_load, "Maintain Sync on track load")
        .on_hover_text("Keep a linked deck ready to join the group when you replace its track. Press Play to start.")
        .changed() {
        app.mark_settings_dirty();
    }
    if ui
        .checkbox(&mut app.library.playback_shift, "Playback Keys Use Shift")
        .on_hover_ui(|ui| {
            ui.strong("Deck shortcuts · A / B");
            ui.label("Enable to require Shift for these shortcuts.");
            ui.label("Play or pause   W / S\nTemporary Cue   I / K\nReverse   Q / A\nCensor   U / J\nNudge   T Y / G H\nKey Lock   F5 / F10\nLoop In / Out on A   O / P\nHot cues   1–5 / 6–0");
            ui.label("Clear a hot cue with Cmd + Shift + number or Ctrl + Shift + number.");
        })
        .changed()
    {
        app.mark_settings_dirty();
    }
    let mut doubles = app.library.instant_doubles;
    if ui.checkbox(&mut doubles, "Instant Doubles").changed() {
        app.set_instant_doubles(doubles);
    }
    ui.small("Loading a track already on another deck copies its position and play state. The new channel starts muted.");
    ui.separator();
    if ui
        .checkbox(&mut app.library.retain_prepared, "Retain tracks in Prepare")
        .changed()
    {
        app.mark_settings_dirty();
    }
    ui.separator();
    if ui
        .checkbox(
            &mut app.library.protect_seek,
            "Protect playing decks from seeks",
        )
        .on_hover_text(
            "Hold Shift to move the playhead on a playing deck. Paused decks always allow seeking.",
        )
        .changed()
    {
        app.mark_settings_dirty();
    }
    ui.separator();
    ui.strong("Library backup");
    ui.label("Includes file paths and metadata. Audio stays in its original location.");
    ui.separator();
    if ui.button("Export backup…").clicked() {
        ui.close();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        if let Some(path) = picker()
            .set_title("Export to a new backup file")
            .set_file_name(format!("Open Play Library {stamp}.json"))
            .save_file()
        {
            app.export_backup(path)?;
        }
    }
    let blocker = app.restore_blocker();
    if ui
        .add_enabled(blocker.is_none(), Button::new("Restore backup…"))
        .clicked()
    {
        ui.close();
        if let Some(path) = picker().set_title("Review a library backup").pick_file() {
            app.stage_restore(path)?;
        }
    }
    if let Some(reason) = blocker {
        ui.colored_label(GOLD, reason);
    }
    Ok(())
}

fn counts(tracks: usize, crates: usize) -> String {
    let track = if tracks == 1 { "track" } else { "tracks" };
    let bin = if crates == 1 { "crate" } else { "crates" };
    format!("{tracks} {track} · {crates} {bin}")
}

fn confirm(ui: &Ui, app: &mut Studio, tracks: usize, crates: usize) -> Result<(), String> {
    let dialog = Modal::new(ui.id().with("restore backup")).show(ui.ctx(), |ui| {
        ui.set_width(392.);
        ui.heading("Replace this library?");
        let current = counts(app.library.rows.len(), app.library.crates().len());
        ui.label(format!("Current · {current}"));
        ui.strong(format!("Backup · {}", counts(tracks, crates)));
        ui.separator();
        ui.label("This unloads paused decks and replaces tracks, crates, Prepare, History, cues, grids, loops, import settings, Instant Doubles, platter speed, mixer settings and the saved session. Music files stay in place.");
        if app.is_temporary() {
            ui.colored_label(GOLD, "Temporary session. Export the current library first if you want to keep it.");
        } else {
            ui.label("A recovery copy of your current library will be saved beside the library file first.");
        }
        let blocker = app.restore_blocker();
        if let Some(reason) = blocker {
            ui.colored_label(GOLD, reason);
        }
        ui.separator();
        ui.horizontal(|ui| {
            let cancel = ui.button("Cancel");
            if ui.is_sizing_pass() {
                cancel.request_focus();
            }
            let replace = ui.add_enabled(blocker.is_none(), Button::new("Replace library"));
            (cancel.clicked(), replace.clicked())
        }).inner
    });
    let (cancel, replace) = dialog.inner;
    if cancel || dialog.should_close() {
        app.cancel_restore_backup();
    } else if replace {
        if let Err(e) = app.apply_restore() {
            app.cancel_restore_backup();
            return Err(e);
        }
        ui.data_mut(|data| {
            data.remove::<usize>(row::selection_id());
            data.remove::<crate::studio::analysis::Options>(analysis::session_id());
            data.remove::<table::ListResults>(ui.id().with("setlist results"));
            data.remove::<crates::Browse>(ui.id().with("crate browser"));
            data.remove::<table::Results>(ui.id().with("library results"));
            data.remove::<(crate::library::Column, bool)>(
                ui.id().with("library results").with("all tracks sort"),
            );
        });
        DragAndDrop::clear_payload(ui.ctx());
    }
    Ok(())
}

pub(super) enum Dialog {
    Analysis(Id),
    Columns,
    Files,
    Midi,
    Backup,
}

pub(super) fn menu(ui: &mut Ui, app: &mut Studio, rect: Rect) -> Option<Dialog> {
    history_export::poll(ui, app);
    let opener = button(ui, rect, "library backup", "Library ▾", INK, CTRL).on_hover_text(
        "Analysis, columns, preview preparation, playback keys, Instant Doubles, Prepare, seek protection and backups",
    );
    if midi::panel(ui, app, &opener) {
        return Some(Dialog::Midi);
    }
    if files::panel(ui, app, &opener) {
        return Some(Dialog::Files);
    }
    if analysis::is_open(ui, opener.id) {
        return Some(Dialog::Analysis(opener.id));
    }
    if columns::configure(ui, app, &opener) {
        return Some(Dialog::Columns);
    }
    let error_id = opener.id.with("error");
    if let Some(error) = ui.data(|d| d.get_temp::<String>(error_id)) {
        let dialog = Modal::new(error_id).show(ui.ctx(), |ui| {
            ui.set_width(360.);
            ui.heading("Library backup");
            ScrollArea::vertical().max_height(200.).show(ui, |ui| {
                ui.label(error);
            });
            ui.button("Dismiss").clicked()
        });
        if dialog.inner || dialog.should_close() {
            ui.data_mut(|d| d.remove::<String>(error_id));
            opener.request_focus();
        }
        return Some(Dialog::Backup);
    }
    let staged = app.restore_summary();
    let result = if let Some((tracks, crates)) = staged {
        confirm(ui, app, tracks, crates)
    } else {
        Popup::menu(&opener)
            .show(|ui| choose(ui, app, opener.id))
            .map_or(Ok(()), |r| r.inner)
    };
    if let Err(error) = result {
        ui.data_mut(|d| d.insert_temp(error_id, error));
        ui.ctx().request_repaint();
        return Some(Dialog::Backup);
    }
    let showing = app.restore_summary().is_some();
    if staged.is_some() != showing {
        if !showing {
            opener.request_focus();
        }
        ui.ctx().request_repaint();
    }
    (staged.is_some() || showing).then_some(Dialog::Backup)
}

#[cfg(test)]
mod tests;
