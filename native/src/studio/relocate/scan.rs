use super::super::folders::scan::scan_until;
use super::Report;
use crate::media;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

type Digest = [u8; 32];

fn checkpoint(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Search cancelled.".into());
    }
    Ok(())
}

pub(super) fn find(
    rows: Vec<(usize, PathBuf, Option<Digest>)>,
    folder: &Path,
    cancel: &AtomicBool,
    checked: &AtomicUsize,
) -> Result<Report, String> {
    checkpoint(cancel)?;
    let root = fs::symlink_metadata(folder).map_err(|e| format!("Cannot open folder: {e}"))?;
    if !root.is_dir() {
        return Err("Select a folder, not a file or symbolic link.".into());
    }
    let mut report = Report::default();
    let mut known = HashSet::with_capacity(rows.len());
    let mut indexed = HashSet::new();
    let mut ambiguous = HashSet::new();
    let mut missing = Vec::new();
    #[cfg(unix)]
    let mut files = HashSet::new();
    for (id, path, digest) in &rows {
        checkpoint(cancel)?;
        known.insert(path.as_path());
        if let Some(hash) = *digest
            && !indexed.insert(hash)
        {
            ambiguous.insert(hash);
        }
        match fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                // A case variant or hard link can also name an indexed file.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    files.insert((meta.dev(), meta.ino()));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                report.missing += 1;
                report.offline.push(*id);
                if let Some(hash) = *digest {
                    missing.push((*id, path, hash));
                } else {
                    report.skipped += 1;
                }
            }
            _ => report.skipped += 1,
        }
    }

    let mut candidates = HashMap::new();
    let wanted: HashSet<_> = missing
        .iter()
        .map(|&(_, _, hash)| hash)
        .filter(|hash| !ambiguous.contains(hash))
        .collect();
    if !wanted.is_empty() {
        let listing = scan_until(folder, || checkpoint(cancel))?;
        report.skipped += listing.skipped;
        for path in listing.paths {
            checkpoint(cancel)?;
            if known.contains(path.as_path()) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                report.skipped += 1;
                continue;
            };
            if !meta.is_file() || !crate::library::Row::backup_path(&path) {
                report.skipped += 1;
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if files.contains(&(meta.dev(), meta.ino())) {
                    continue;
                }
            }
            let result = media::identity(&path);
            checked.fetch_add(1, Ordering::Relaxed);
            match result {
                Ok(hash) if wanted.contains(&hash) => {
                    // Finish the entire scan before offering any match. A second
                    // copy later in the tree invalidates the first candidate.
                    if candidates.insert(hash, path).is_some() {
                        ambiguous.insert(hash);
                    }
                }
                Ok(_) => {}
                Err(_) => report.skipped += 1,
            }
        }
    }
    checkpoint(cancel)?;
    for (id, original, hash) in missing {
        if ambiguous.contains(&hash) {
            report.ambiguous += 1;
        } else if let Some(new) = candidates.remove(&hash) {
            report.matches.push((id, original.clone(), new, hash));
        }
    }
    Ok(report)
}

#[test]
fn relocate_requires_one_missing_owner_and_one_unclaimed_copy() {
    let dir = std::env::temp_dir().join(format!("openplay-ambiguous-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let first = dir.join("first.wav");
    let second = dir.join("second.wav");
    fs::write(&first, crate::checks::recovery::fixture_wav()).unwrap();
    let hash = media::identity(&first).unwrap();
    let missing = (0, dir.join("gone.wav"), Some(hash));
    let search = |rows| find(rows, &dir, &AtomicBool::new(false), &AtomicUsize::new(0)).unwrap();
    let known = search(vec![missing.clone(), (1, first.clone(), Some(hash))]);
    let multiple = search(vec![missing.clone(), (1, dir.join("lost.wav"), Some(hash))]);
    let claimed = search(vec![missing.clone(), (1, first.clone(), None)]);
    fs::copy(&first, &second).unwrap();
    let copies = search(vec![missing]);
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        (known.ambiguous, multiple.ambiguous, copies.ambiguous),
        (1, 2, 1)
    );
    for report in [known, multiple, claimed, copies] {
        assert!(report.matches.is_empty());
    }
}
