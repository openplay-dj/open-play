use super::*;
use std::collections::VecDeque;
mod drop_load;
use drop_load::{Claim, Drops};
mod playlist;
pub(crate) mod scan;

#[derive(Clone, Copy)]
pub enum Destination {
    Library,
    NewCrates,
    Existing(usize),
}

pub(super) struct Batch {
    pub paths: std::vec::IntoIter<PathBuf>,
    pub epoch: u64,
    dest: Destination,
    name: String,
    rows: Vec<usize>,
    skipped: usize,
    claim: Option<Claim>,
}

impl Batch {
    pub fn files(paths: std::vec::IntoIter<PathBuf>, epoch: u64) -> Self {
        Self {
            paths,
            epoch,
            dest: Destination::Library,
            name: String::new(),
            rows: Vec::new(),
            skipped: 0,
            claim: None,
        }
    }

    pub fn accepted(&mut self, row: usize) {
        if !matches!(self.dest, Destination::Library) {
            self.rows.push(row);
        }
    }

    pub fn finish(self, library: &mut Library) -> Option<String> {
        let result = match self.dest {
            Destination::Library => return None,
            Destination::NewCrates => library.crate_from_folder(&self.name, self.rows),
            Destination::Existing(i) => library.append_tracks(i, self.rows),
        };
        let mut message = result.unwrap_or_else(|error| error);
        if self.skipped > 0 {
            message.push_str(&format!(" · {} skipped", self.skipped));
        }
        Some(message)
    }
}

#[derive(Default)]
pub(super) struct Folders {
    drops: Drops,
    requests: VecDeque<Request>,
    worker: Option<Receiver<Result<Batch, String>>>,
    export: Option<export::Export>,
    history: Option<export::Export>,
    recovery: Option<export::Export>,
}

impl Folders {
    pub fn busy(&self) -> bool {
        self.worker.is_some()
            || !self.requests.is_empty()
            || self.export.is_some()
            || self.history.is_some()
            || self.recovery.is_some()
    }
}

// A single bounded worker performs filesystem calls, including determining
// whether a dropped path points at a directory on an external volume.
struct Request {
    paths: Vec<PathBuf>,
    dest: Destination,
    epoch: u64,
    claim: Option<Claim>,
}

fn collect(
    Request {
        paths,
        dest,
        epoch,
        claim,
    }: Request,
    tx: mpsc::SyncSender<Result<Batch, String>>,
) {
    // Flush each run of loose tracks before the next folder or playlist.
    // Registration then appends batches in drop order, keeping the first occurrence.
    let flush = |files: &mut Vec<PathBuf>| {
        if files.is_empty() {
            return Ok(());
        }
        let mut batch = Batch::files(std::mem::take(files).into_iter(), epoch);
        batch.claim = claim;
        if let Destination::Existing(_) = dest {
            batch.dest = dest;
        }
        tx.send(Ok(batch))
    };
    let mut files = Vec::new();
    for path in paths {
        if path.to_str().is_none() {
            if tx
                .send(Err(
                    "Skipped a path that cannot be saved in this library.".into()
                ))
                .is_err()
            {
                return;
            }
            continue;
        }
        let directory = path.is_dir();
        if !directory && !playlist::is_playlist(&path) {
            if scan::supported(&path) {
                files.push(path);
            }
            continue;
        }
        if flush(&mut files).is_err() {
            return;
        }
        if !directory {
            if tx.send(playlist::read_batch(&path, dest, epoch)).is_err() {
                return;
            }
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported")
            .to_owned();
        let result = scan::scan(&path).and_then(|scan| {
            if scan.paths.is_empty() {
                return Err(format!("No supported music found in {name}."));
            }
            Ok(Batch {
                dest,
                name,
                skipped: scan.skipped,
                ..Batch::files(scan.paths.into_iter(), epoch)
            })
        });
        if tx.send(result).is_err() {
            return;
        }
    }
    let _ = flush(&mut files);
}

#[derive(Clone, Copy)]
pub enum CrateEdit {
    MoveTo(usize),
    Remove,
}

impl Studio {
    // Existing-crate drops hold a numeric destination until registration finishes.
    // Once rows are registered the decoder works exclusively with track IDs.
    pub fn crate_order_busy(&self) -> bool {
        self.folders.busy() || self.registering()
    }

    pub fn edit_crate_order(&mut self, from: usize, edit: CrateEdit) -> Result<(), String> {
        if self.crate_order_busy() {
            return Err("Wait for file registration to finish.".into());
        }
        match edit {
            CrateEdit::MoveTo(index) => self.library.move_crate(from, index)?,
            CrateEdit::Remove => self.library.remove_crate(from)?,
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn import_folder(&mut self, path: PathBuf) {
        self.import_drop(vec![path], Destination::NewCrates);
    }

    pub fn import_drop(&mut self, paths: Vec<PathBuf>, dest: Destination) {
        if let Destination::Existing(i) = dest {
            // A queued playlist could otherwise create a new crate at this index.
            let Some(target) = self.library.crates().get(i) else {
                self.message = "That crate is missing. Choose another crate.".into();
                return;
            };
            if target.smart.is_some() {
                self.message = "Smart crates use rules. Import into All tracks first.".into();
                return;
            }
        }
        self.enqueue_drop(paths, dest, None);
    }

    fn enqueue_drop(&mut self, paths: Vec<PathBuf>, dest: Destination, claim: Option<Claim>) {
        self.folders.requests.push_back(Request {
            paths,
            dest,
            epoch: self.preparation_epoch,
            claim,
        });
        self.poll_folders();
    }

    pub(super) fn poll_folders(&mut self) {
        self.poll_exports();
        if let Some(worker) = &self.folders.worker {
            if self.registering() {
                return;
            }
            match worker.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.folders.worker = None,
                Ok(Ok(batch)) => {
                    self.imports.push_back(batch);
                    return;
                }
                Ok(Err(error)) => {
                    self.message = error;
                    return;
                }
            }
        }
        if let Some(request) = self.folders.requests.pop_front() {
            let (tx, rx) = mpsc::sync_channel(1);
            match std::thread::Builder::new()
                .name("open-play-folders".into())
                .spawn(move || collect(request, tx))
            {
                Ok(_) => self.folders.worker = Some(rx),
                Err(error) => self.message = format!("Could not start import: {error}"),
            }
        }
    }
}

impl Studio {
    pub(crate) fn recovering_recording(&self) -> bool {
        self.folders.recovery.is_some()
    }

    pub(crate) fn recover_recording(&mut self, path: PathBuf) -> Result<(), String> {
        use crate::recording::{Status, recover};
        if self.recovering_recording()
            || matches!(
                self.audio.record_status(),
                Status::Recording { .. } | Status::Finishing
            )
        {
            return Err("Finish recording or recovery before choosing another take.".into());
        }
        let folder = self.audio.recording_folder()?.to_owned();
        self.folders.recovery = Some(export::Export::start("open-play-recovery", move || {
            recover(&folder, &path)
        })?);
        self.message = "Recovering a separate WAV copy…".into();
        Ok(())
    }
}
