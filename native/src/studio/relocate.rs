use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
mod alternate;
pub(super) use alternate::missing;
mod rescan;
mod scan;

type Candidate = (usize, PathBuf, PathBuf, [u8; 32]);
const STALE_REVIEW: &str = "Library paths changed. Find moved tracks again.";

#[derive(Default)]
pub struct Report {
    pub missing: usize,
    offline: Vec<usize>,
    pub ambiguous: usize,
    pub skipped: usize,
    pub matches: Vec<Candidate>,
    pub excluded: std::collections::HashSet<usize>,
}

enum Event {
    Found(Report),
    Alternate(alternate::Verified),
    Scanned(rescan::Availability),
    Verified(Candidate),
    Skipped,
    Finished,
    Error(String),
}

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    checked: AtomicUsize,
}

#[derive(Default)]
pub struct Relocation {
    pub report: Option<Report>,
    pub status: String,
    pub issues: Vec<(usize, &'static str)>,
    touched: std::collections::HashSet<usize>,
    progress: Arc<Progress>,
    receiver: Option<Receiver<Event>>,
    review_revision: u64,
    moved: usize,
    skipped: usize,
}

impl Drop for Relocation {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Relocation {
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }
    pub fn running(&self) -> bool {
        self.receiver.is_some()
    }
    pub fn checked(&self) -> usize {
        self.progress.checked.load(Ordering::Relaxed)
    }
    fn start(
        &mut self,
        label: &str,
        work: impl FnOnce(&Progress, &mpsc::SyncSender<Event>) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        let progress = Arc::new(Progress::default());
        let worker = progress.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("open-play-relocate".into())
            .spawn(move || {
                if let Err(error) = work(&worker, &tx) {
                    let _ = tx.send(Event::Error(error));
                }
            })
            .map_err(|e| e.to_string())?;
        self.receiver = Some(rx);
        self.progress = progress;
        self.status = label.into();
        self.moved = 0;
        self.skipped = 0;
        self.report = None;
        self.issues.clear();
        self.touched.clear();
        Ok(())
    }
}

impl Studio {
    pub fn find_moved(&mut self, folder: PathBuf) -> Result<(), String> {
        if self.relocation.running() {
            return Err("A search is already running.".into());
        }
        let folder = std::path::absolute(folder).map_err(|e| e.to_string())?;
        let rows = self.library.rows.clone();
        self.relocation.start("Searching", move |progress, tx| {
            let rows = rows
                .into_iter()
                .enumerate()
                .map(|(i, r)| (i, r.path.clone(), r.pcm_sha256))
                .collect();
            let report = scan::find(rows, &folder, &progress.cancel, &progress.checked)?;
            let _ = tx.send(Event::Found(report));
            Ok(())
        })?;
        self.relocation.review_revision = self.library.path_revision;
        Ok(())
    }

    pub fn apply_moves(&mut self) -> Result<(), String> {
        // A newly imported path can claim a match through a hard link or case alias.
        if self.relocation.report.is_some()
            && self.relocation.review_revision != self.library.path_revision
        {
            self.relocation.report = None;
            return Err(STALE_REVIEW.into());
        }
        let report = self
            .relocation
            .report
            .as_mut()
            .filter(|r| !r.matches.is_empty())
            .ok_or("Find moved tracks first.")?;
        let excluded = std::mem::take(&mut report.excluded);
        let matches = std::mem::take(&mut report.matches);
        self.relocation.start("Verifying", move |progress, tx| {
            // A drive can reconnect or a file can change during review.
            // Recheck each pair immediately before committing its new reference.
            for (i, pair) in matches.into_iter().enumerate() {
                if excluded.contains(&i) {
                    continue;
                }
                if progress.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (_, old, new, hash) = &pair;
                let valid = std::fs::symlink_metadata(new).is_ok_and(|m| m.is_file())
                    && media::identity(new).is_ok_and(|digest| digest == *hash)
                    && std::fs::symlink_metadata(old)
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
                progress.checked.fetch_add(1, Ordering::Relaxed);
                if tx
                    .send(if valid {
                        Event::Verified(pair)
                    } else {
                        Event::Skipped
                    })
                    .is_err()
                {
                    return Ok(());
                }
            }
            let _ = tx.send(Event::Finished);
            Ok(())
        })
    }

    fn install_move(&mut self, (id, old, new, digest): Candidate) -> bool {
        // Never install a result against a newer request for this same row.
        if self.job.as_ref().is_some_and(|j| j.index == id)
            || self.library.index(&old) != Some(id)
            || self.library.rows[id].pcm_sha256 != Some(digest)
            || self.library.move_reference(id, new.clone()).is_err()
        {
            return false;
        }
        for loaded in &mut self.loaded {
            if loaded.as_ref() == Some(&old) {
                *loaded = Some(new.clone());
            }
        }
        self.source_status(id, false);
        self.mark_row(id, false);
        true
    }

    pub(super) fn poll_relocation(&mut self) {
        let Some(rx) = &self.relocation.receiver else {
            return;
        };
        let event = match rx.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Event::Error("File search stopped.".into()),
        };
        let cancelled = self.relocation.progress.cancel.load(Ordering::Relaxed);
        let paths_changed = self.relocation.review_revision != self.library.path_revision;
        match event {
            Event::Verified(pair) => {
                if !cancelled && !paths_changed && self.install_move(pair) {
                    // Our own moves leave the remaining matches in this review valid.
                    self.relocation.review_revision = self.library.path_revision;
                    self.relocation.moved += 1;
                } else {
                    self.relocation.skipped += 1;
                }
                return;
            }
            Event::Skipped => {
                self.relocation.skipped += 1;
                return;
            }
            Event::Alternate(check) if !cancelled => {
                self.relocation.status = self.finish_alternate(check).unwrap_or_else(|e| e);
            }
            Event::Scanned(result) if !cancelled => self.finish_rescan(result),
            Event::Found(_) if !cancelled && paths_changed => {
                self.relocation.status = STALE_REVIEW.into();
            }
            Event::Found(mut report) if !cancelled => {
                for id in report.offline.drain(..) {
                    if self.library.rows[id].alternate.is_none()
                        && !self.relocation.touched.contains(&id)
                    {
                        self.failed.insert(id);
                    }
                }
                self.relocation.status = format!(
                    "{} missing · {} matched · {} ambiguous · {} skipped",
                    report.missing,
                    report.matches.len(),
                    report.ambiguous,
                    report.skipped
                );
                self.relocation.report = Some(report);
            }
            Event::Error(e) if !cancelled => self.relocation.status = e,
            _ => {
                let label = if cancelled { "Cancelled" } else { "Finished" };
                self.relocation.status = format!(
                    "{label} · {} relinked · {} skipped",
                    self.relocation.moved, self.relocation.skipped
                );
                if self.relocation.moved > 0 && self.save_error.is_none() {
                    self.save();
                }
            }
        }
        self.relocation.receiver = None;
        self.message = format!("{} · Library → Files and playlists", self.relocation.status);
    }
}
