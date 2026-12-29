use super::*;
use crate::library::{Row, playlist};
use crate::studio::export::Export;

pub(super) fn is_playlist(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8"))
}

pub(super) fn read_batch(path: &Path, dest: Destination, epoch: u64) -> Result<Batch, String> {
    let paths = playlist::read(path)?;
    Ok(Batch {
        name: title(path),
        dest: match dest {
            Destination::Existing(_) => dest,
            Destination::Library | Destination::NewCrates => Destination::NewCrates,
        },
        ..Batch::files(paths.into_iter(), epoch)
    })
}

impl Studio {
    pub(crate) fn import_playlist(&mut self, file: PathBuf) {
        if !is_playlist(&file) {
            self.message = "Choose a local .m3u or .m3u8 playlist file.".into();
            return;
        }
        self.import_drop(vec![file], Destination::NewCrates);
    }

    #[cfg(test)]
    pub fn export_playlist(&mut self, index: usize, path: PathBuf) -> Result<(), String> {
        self.export_playlist_rows(self.playlist_rows(index)?, path)
    }

    // Keep the original paths and order even if the crate changes while choosing a file.
    pub(crate) fn playlist_rows(&self, index: usize) -> Result<Vec<Arc<Row>>, String> {
        if self.folders.export.is_some() {
            return Err("Wait for the current export to finish.".into());
        }
        let members = self.library.crate_members(index).ok_or("Choose a crate.")?;
        if members.is_empty() {
            return Err("Choose tracks to export.".into());
        }
        Ok(members
            .into_iter()
            .map(|id| self.library.rows[id].clone())
            .collect())
    }

    pub(crate) fn export_playlist_rows(
        &mut self,
        rows: Vec<Arc<Row>>,
        path: PathBuf,
    ) -> Result<(), String> {
        if self.folders.export.is_some() {
            return Err("Wait for the current export to finish.".into());
        }
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        if self.library.index(&path).is_some() {
            return Err("Choose a new playlist path.".into());
        }
        self.folders.export = Some(Export::start("open-play-playlist", move || {
            let paths = rows.into_iter().map(|r| r.path.clone()).collect::<Vec<_>>();
            playlist::write(&path, &paths)?;
            Ok(format!(
                "Saved {} references to {}",
                paths.len(),
                path.display()
            ))
        })?);
        self.message = "Saving playlist…".into();
        Ok(())
    }

    pub(crate) fn exporting_history(&self) -> bool {
        self.folders.history.is_some()
    }

    pub(crate) fn write_history(
        &mut self,
        write: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) -> Result<(), String> {
        if self.exporting_history() {
            return Err("Wait for the current History export to finish.".into());
        }
        self.folders.history = Some(Export::start("open-play-history", write)?);
        self.message = "Saving History…".into();
        Ok(())
    }

    pub(super) fn poll_exports(&mut self) {
        for slot in [
            &mut self.folders.export,
            &mut self.folders.history,
            &mut self.folders.recovery,
        ] {
            if slot.as_ref().is_some_and(Export::ready)
                && let Some(export) = slot.take()
            {
                self.message = export.finish().unwrap_or_else(|error| error);
            }
        }
    }
}
