use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Availability {
    pub(super) failed: HashSet<usize>,
    pub(super) issues: Vec<(usize, &'static str)>,
    recovered: Vec<usize>,
}

impl Studio {
    // Successful reads and new failures take precedence over a scan started earlier.
    pub(in crate::studio) fn source_status(&mut self, index: usize, failed: bool) {
        if self.relocation.running() {
            self.relocation.touched.insert(index);
        }
        if failed {
            self.failed.insert(index);
        } else {
            self.failed.remove(&index);
        }
    }

    pub fn rescan_library(&mut self) -> Result<(), String> {
        if self.relocation.running() {
            return Err("A search is already running.".into());
        }
        let rows = self.library.rows.clone();
        let retry = self.failed.clone();
        self.relocation
            .start("Checking library", move |progress, tx| {
                let mut result = Availability::default();
                for (i, row) in rows.iter().enumerate() {
                    if progress.cancel.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    // Do not decode a healthy collection on every drive check.
                    // A failed file must match its saved PCM before Retry goes away.
                    // A fallback is useful only if it still has the expected samples.
                    // Check the original first, including if its path has been reused.
                    let path = row
                        .alternate
                        .filter(|_| missing(&row.path))
                        .and_then(|source| rows.get(source))
                        .map_or(&row.path, |other| &other.path);
                    let issue = match std::fs::metadata(path) {
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some("Missing"),
                        Ok(file) if file.is_file() => {
                            if !retry.contains(&i) && row.alternate.is_none() {
                                None
                            } else if let Some(expected) = row.pcm_sha256 {
                                match media::identity(path) {
                                    Ok(hash) if hash == expected => None,
                                    Ok(_) => Some("Different audio"),
                                    Err(_) => Some("Cannot decode"),
                                }
                            } else {
                                Some("Retry to verify")
                            }
                        }
                        _ => Some("Unavailable"),
                    };
                    if let Some(reason) = issue {
                        result.failed.insert(i);
                        result.issues.push((i, reason));
                    } else if retry.contains(&i) {
                        result.recovered.push(i);
                    }
                    progress.checked.fetch_add(1, Ordering::Relaxed);
                }
                let _ = tx.send(Event::Scanned(result));
                Ok(())
            })
    }

    pub(super) fn finish_rescan(&mut self, mut result: Availability) {
        let touched = &self.relocation.touched;
        for &i in touched {
            if self.failed.contains(&i) {
                result.failed.insert(i);
            } else {
                result.failed.remove(&i);
            }
        }
        result.issues.retain(|(i, _)| !touched.contains(i));
        result.issues.extend(
            touched
                .iter()
                .filter(|i| self.failed.contains(i))
                .map(|&i| (i, "Retry to verify")),
        );
        self.failed = result.failed;
        self.relocation.status = format!(
            "{} paths checked · {} reconnected · {} need attention",
            self.relocation.checked(),
            result
                .recovered
                .iter()
                .filter(|i| !touched.contains(i))
                .count(),
            self.failed.len()
        );
        self.relocation.issues = result.issues;
    }
}
