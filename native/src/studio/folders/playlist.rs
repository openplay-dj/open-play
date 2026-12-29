use super::*;
use crate::library::playlist;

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
    pub fn export_playlist(&mut self, index: usize, path: PathBuf) -> Result<(), String> {
        if self.folders.export.is_some() {
            return Err("Wait for the current export to finish.".into());
        }
        if self.library.index(&path).is_some() {
            return Err("Choose a new playlist path.".into());
        }
        let members = self.library.crate_members(index).ok_or("Choose a crate.")?;
        let rows: Vec<_> = members
            .into_iter()
            .map(|id| self.library.rows[id].clone())
            .collect();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("open-play-playlist".into())
            .spawn(move || {
                let paths = rows.into_iter().map(|r| r.path.clone()).collect::<Vec<_>>();
                let message = match playlist::write(&path, &paths) {
                    Ok(()) => format!("Saved {} references to {}", paths.len(), path.display()),
                    Err(e) => e,
                };
                let _ = tx.send(message);
            })
            .map_err(|e| e.to_string())?;
        self.folders.export = Some(rx);
        self.message = "Saving playlist…".into();
        Ok(())
    }

    pub(super) fn poll_playlist(&mut self) {
        if let Some(rx) = &self.folders.export {
            self.message = match rx.try_recv() {
                Ok(message) => message,
                Err(TryRecvError::Disconnected) => "Playlist export stopped.".into(),
                Err(TryRecvError::Empty) => return,
            };
            self.folders.export = None;
        }
    }
}
