use std::fs::{self, File, TryLockError};
use std::path::Path;

pub fn claim(library: Option<&Path>) -> Result<Option<File>, String> {
    let Some(path) = library else {
        return Ok(None);
    };
    // Saving replaces the library inode. Keep the sibling in place across
    // launches and let closing the handle release the OS lock.
    let lock = path.with_added_extension("lock");
    if let Some(parent) = lock.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create library folder {}: {e}", parent.display()))?;
    }
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock)
        .map_err(|e| format!("Cannot open library lock {}: {e}", lock.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(format!(
            "The library {} is already open. Quit the other Open Play window or launch with --temporary for a separate, unsaved session.",
            path.display()
        )),
        Err(TryLockError::Error(e)) => Err(format!("Cannot lock library {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::claim;
    use crate::{library::Library, studio::Studio};
    use std::fs;
    use std::time::{Duration, Instant};

    #[test]
    fn stale_quit_cannot_replace_a_newer_library() {
        let dir = std::env::temp_dir().join(format!("open-play-profile-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("library.json");
        let lease = claim(Some(&path)).unwrap();
        let mut first = Studio::new(2, Some(path.clone()), false).unwrap();
        let assert_busy = || {
            let error = claim(Some(&path)).unwrap_err();
            assert!(error.contains("already open") && error.contains("--temporary"));
        };
        assert_busy();
        assert!(claim(None).unwrap().is_none());
        first.library.create_crate("Keep").unwrap();
        first.mark_dirty();
        first.save();
        let deadline = Instant::now() + Duration::from_secs(5);
        while first.saving() {
            first.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(first.save_error.is_none());
        assert_eq!(
            Library::open(Some(path.clone())).unwrap().crates()[0].name,
            "Keep"
        );
        assert_busy();
        first.library.vertical_waves = true;
        first.mark_settings_dirty();
        drop(first);
        assert_busy();
        drop(lease);
        let reopened = claim(Some(&path)).unwrap();
        let saved = Library::open(Some(path)).unwrap();
        drop(reopened);
        fs::remove_dir_all(dir).unwrap();
        assert!(saved.vertical_waves);
        assert_eq!(
            saved.crates().first().map(|c| c.name.as_str()),
            Some("Keep")
        );
    }
}
