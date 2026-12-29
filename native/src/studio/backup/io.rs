use super::{Library, PathBuf, Studio};
use crate::studio::{export::Export, session::Session};
use std::thread::{Builder, JoinHandle};
use std::time::Instant;

pub(in crate::studio) struct Job(Task);

enum Task {
    Write(Export),
    Read {
        worker: JoinHandle<Result<Library, String>>,
        origin: Option<Box<Origin>>,
    },
}

#[derive(PartialEq)]
struct Origin {
    generation: u64,
    paths: u64,
    decks: [u64; 4],
    count: usize,
    last_write: Instant,
    session: Option<Session>,
    edited: bool,
}

impl Origin {
    fn capture(app: &Studio) -> Self {
        Self {
            generation: app.generation,
            paths: app.library.path_revision,
            decks: app.deck_epoch,
            count: app.count,
            last_write: app.last_write,
            session: app.current_session(),
            edited: false,
        }
    }
}

impl Job {
    pub(super) fn cancel_read(&mut self) {
        if let Task::Read { origin, .. } = &mut self.0 {
            *origin = None;
        }
    }
}

impl Studio {
    pub(crate) fn reading_backup(&self) -> bool {
        matches!(
            &self.backup_io,
            Some(Job(Task::Read {
                origin: Some(_),
                ..
            }))
        )
    }

    pub(crate) fn backup_status(&self) -> Option<&'static str> {
        Some(match &self.backup_io.as_ref()?.0 {
            Task::Write(_) => "Saving backup…",
            Task::Read { .. } => "Reading backup…",
        })
    }

    fn backup_available(&self) -> Result<(), String> {
        if self.backup_io.is_some() || self.picker.pending() || self.staged_backup.is_some() {
            return Err("Finish the current file selection or backup first.".into());
        }
        Ok(())
    }

    pub(crate) fn begin_backup_export(&mut self, path: PathBuf) -> Result<(), String> {
        self.backup_available()?;
        // Capture at acceptance, even when automatic saving has failed.
        let snapshot = self.snapshot_for_backup();
        let worker = Export::start("open-play-backup-export", move || {
            snapshot.export_backup(&path)?;
            Ok(format!("Metadata saved to {}", path.display()))
        })?;
        self.backup_error = None;
        self.backup_io = Some(Job(Task::Write(worker)));
        Ok(())
    }

    pub(crate) fn begin_backup_read(&mut self, path: PathBuf) -> Result<(), String> {
        self.backup_available()?;
        if let Some(reason) = self.restore_blocker() {
            return Err(reason.into());
        }
        let origin = Some(Box::new(Origin::capture(self)));
        let worker = Builder::new()
            .name("open-play-backup-read".into())
            .spawn(move || Library::read_backup(&path))
            .map_err(|e| format!("Cannot start backup read: {e}"))?;
        self.backup_error = None;
        self.backup_io = Some(Job(Task::Read { worker, origin }));
        Ok(())
    }

    pub(in crate::studio) fn poll_backup(&mut self) {
        let Some(Job(task)) = self.backup_io.take() else {
            return;
        };
        let result = match task {
            Task::Write(export) if export.ready() => {
                export.finish().map(|message| self.message = message)
            }
            Task::Read { worker, origin } if worker.is_finished() => {
                let result = worker
                    .join()
                    .unwrap_or_else(|_| Err("Backup reader stopped.".into()));
                let Some(origin) = origin else { return };
                result.and_then(|library| {
                    if let Some(reason) = self.restore_blocker() {
                        return Err(reason.into());
                    }
                    if self.staged_backup.is_some() || *origin != Origin::capture(self) {
                        return Err("The library or decks changed. Select the backup again.".into());
                    }
                    self.staged_backup = Some(library);
                    Ok(())
                })
            }
            mut pending => {
                // A temporary session can clear dirty settings on the next save
                // without advancing either generation or the disk timestamp.
                if let Task::Read {
                    origin: Some(origin),
                    ..
                } = &mut pending
                {
                    origin.edited |= self.saving();
                }
                self.backup_io = Some(Job(pending));
                return;
            }
        };
        self.backup_error = result.err();
    }
}

#[cfg(test)]
#[test]
fn backup_worker_keeps_snapshot_and_rechecks_before_review() {
    use std::{fs, time::Duration};
    let root = std::env::temp_dir().join(format!("openplay-backup-worker-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("set.json");
    let mut app = Studio::new(4, None, false).unwrap();
    let settle = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.backup_status().is_some() {
            assert!(app.busy() && Instant::now() < deadline);
            app.tick();
            std::thread::yield_now();
        }
    };
    app.library.add(root.join("offline.wav"));
    app.library.set_preview(0, &[[0.5; 3]], 12.);
    app.library.edit_row(0).cues[0] = Some(3.);
    app.begin_backup_export(path.clone()).unwrap();
    assert_eq!(app.backup_status(), Some("Saving backup…"));
    assert!(app.begin_backup_read(path.clone()).is_err());
    app.library.edit_row(0).cues[0] = Some(6.);
    settle(&mut app);
    assert!(app.backup_error.is_none(), "{:?}", app.backup_error);
    let bytes = fs::read(&path).unwrap();
    app.begin_backup_export(path.clone()).unwrap();
    settle(&mut app);
    assert!(app.backup_error.as_deref().unwrap().contains("exists"));
    assert_eq!(fs::read(&path).unwrap(), bytes);

    app.begin_backup_read(path.clone()).unwrap();
    assert_eq!(app.backup_status(), Some("Reading backup…"));
    assert!(app.begin_backup_export(path.clone()).is_err());
    app.library.add(root.join("another.wav"));
    settle(&mut app);
    assert!(app.backup_error.as_deref().unwrap().contains("changed"));
    assert!(app.restore_summary().is_none());
    app.begin_backup_read(path.clone()).unwrap();
    app.held[3] = true;
    settle(&mut app);
    assert!(app.backup_error.as_deref().unwrap().contains("Pause"));
    assert!(app.restore_summary().is_none());
    app.held[3] = false;
    app.begin_backup_read(path.clone()).unwrap();
    assert!(app.reading_backup());
    app.cancel_restore_backup();
    assert!(!app.reading_backup());
    settle(&mut app);
    assert!(app.backup_error.is_none() && app.restore_summary().is_none());

    app.begin_backup_read(path.clone()).unwrap();
    settle(&mut app);
    assert_eq!(app.restore_summary(), Some((1, 0)));
    assert_eq!(app.library.rows[0].cues[0], Some(6.));
    fs::remove_file(path).unwrap();
    app.apply_restore().unwrap();
    assert_eq!(app.library.rows[0].cues[0], Some(3.));
    let final_path = root.join("quit.json");
    app.begin_backup_export(final_path.clone()).unwrap();
    drop(app);
    assert_eq!(
        Library::read_backup(&final_path).unwrap().rows[0].cues[0],
        Some(3.)
    );
    fs::remove_dir_all(root).unwrap();
}
