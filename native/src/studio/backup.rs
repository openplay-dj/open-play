use super::{Library, PathBuf, Studio};
use crate::recording::Status;

mod io;
pub(super) use io::Job;

impl Studio {
    pub fn is_temporary(&self) -> bool {
        self.temporary
    }

    fn snapshot_for_backup(&self) -> Library {
        let mut copy = self.library.clone();
        if let Some(session) = self.current_session() {
            copy.session = session;
        }
        copy
    }

    #[cfg(test)]
    pub fn export_backup(&mut self, path: PathBuf) -> Result<(), String> {
        // Export stays available after a failed automatic save.
        self.snapshot_for_backup().export_backup(&path)?;
        self.message = format!("Metadata saved to {}", path.display());
        Ok(())
    }

    pub fn restore_blocker(&self) -> Option<&'static str> {
        if self.backup_io.is_some() {
            return Some("Wait for the current backup operation to finish.");
        }
        if self.picker.pending() {
            return Some("Finish choosing files before restoring a library.");
        }
        if matches!(
            self.audio.record_status(),
            Status::Recording { .. } | Status::Finishing
        ) {
            return Some("Stop recording and wait for the file to finish saving.");
        }
        if self.busy() || !self.queue.is_empty() {
            return Some(if self.preparation_paused && !self.queue.is_empty() {
                "Resume preparation and wait for it to finish."
            } else {
                "Wait for imports, analysis and deck loads to finish."
            });
        }
        if self.save_error.is_some() {
            return Some("Retry the failed library save before restoring.");
        }
        if self.saving() {
            return Some("Wait for the current library save to finish.");
        }
        if self.held.contains(&true)
            || self.audio.edit(|e| {
                e.decks
                    .iter()
                    .any(|d| d.playing || d.auditioning() || d.scratching() || d.rolling())
            })
        {
            return Some("Pause all decks and release Cue, scratch and pad controls first.");
        }
        None
    }

    #[cfg(test)]
    pub fn stage_restore(&mut self, path: PathBuf) -> Result<(), String> {
        self.cancel_restore_backup();
        if let Some(reason) = self.restore_blocker() {
            return Err(reason.into());
        }
        self.staged_backup = Some(Library::read_backup(&path)?);
        Ok(())
    }
    pub fn restore_summary(&self) -> Option<(usize, usize)> {
        self.staged_backup
            .as_ref()
            .map(|b| (b.rows.len(), b.crates().len()))
    }
    pub fn cancel_restore_backup(&mut self) {
        if let Some(job) = &mut self.backup_io {
            job.cancel_read();
        }
        self.staged_backup = None;
    }

    pub fn apply_restore(&mut self) -> Result<(), String> {
        // Confirm the exact snapshot shown, even if the selected file changed.
        // No load, writer or active deck can cross this synchronous UI operation.
        if let Some(reason) = self.restore_blocker() {
            return Err(reason.into());
        }
        let current = self.snapshot_for_backup();
        let backup = self
            .staged_backup
            .as_mut()
            .ok_or("Select a backup to restore.")?;
        let recovery = if self.startup.is_some() {
            backup.install_first(&current)?;
            None
        } else {
            backup.install_backup(&current)?
        };
        // Unload against the old library so its assignments cannot overwrite the new ones.
        for d in 0..4 {
            self.unload(d);
        }
        self.set_autoplay(false);
        self.relocation = Default::default();
        self.disconnect_midi();
        self.library = self.staged_backup.take().unwrap();
        self.saved_selection = self.library.selected_row;
        self.reset_drops();
        self.dirty = false;
        self.batch_dirty = false;
        self.gain_changed = None;
        self.gain_pointer_down = false;
        self.audio.edit(|e| {
            e.apply_mixer(self.library.mixer.settings);
            e.bar_sync = self.library.bar_sync;
            for (d, route) in e.decks.iter_mut().zip(self.library.routes) {
                d.division = self.library.division;
                d.route = route;
                d.filter = 0.;
            }
        });
        self.session_load = Default::default();
        self.active_deck = None;
        self.held.fill(false);
        self.rolls = Default::default();
        self.censor_hold = None;
        self.search.clear();
        self.failed.clear();
        self.generation = self.generation.wrapping_add(1);
        self.preparation_paused = false;
        self.message = match recovery {
            Some(path) => format!(
                "Library restored. Previous library saved to {}",
                path.display()
            ),
            None if self.startup.is_some() => {
                "Library recovered. The unfinished save was kept.".into()
            }
            None => "Library restored for this temporary session.".into(),
        };
        Ok(())
    }
}
