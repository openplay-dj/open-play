use std::fs;
use std::path::{Path, PathBuf};

const AUDIO: [&str; 7] = ["mp3", "wav", "flac", "m4a", "aiff", "aif", "ogg"];

pub(crate) fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| AUDIO.iter().any(|a| ext.eq_ignore_ascii_case(a)))
}

// Compare digit runs numerically without parsing an unbounded track number.
fn natural(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    while !a.is_empty() && !b.is_empty() {
        let left = a.bytes().take_while(u8::is_ascii_digit).count();
        let right = b.bytes().take_while(u8::is_ascii_digit).count();
        let order = if left > 0 && right > 0 {
            let x = a[..left].trim_start_matches('0');
            let y = b[..right].trim_start_matches('0');
            a = &a[left..];
            b = &b[right..];
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            let x = a.chars().next().unwrap();
            let y = b.chars().next().unwrap();
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase())
        };
        if !order.is_eq() {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

pub(crate) struct Scan {
    pub paths: Vec<PathBuf>,
    pub skipped: usize,
}

pub(crate) fn scan(root: &Path) -> Result<Scan, String> {
    scan_until(root, || Ok(()))
}

pub(crate) fn scan_until(
    root: &Path,
    checkpoint: impl Fn() -> Result<(), String>,
) -> Result<Scan, String> {
    let mut folders = vec![root.to_path_buf()];
    let mut paths = Vec::new();
    let mut skipped = 0;
    while let Some(folder) = folders.pop() {
        checkpoint()?;
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if folder == root => {
                return Err(format!("Cannot scan {}: {e}", root.display()));
            }
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        for entry in entries {
            checkpoint()?;
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            // DirEntry::file_type inspects the entry without following links.
            let Ok(kind) = entry.file_type() else {
                skipped += 1;
                continue;
            };
            if kind.is_symlink() {
                skipped += 1;
            } else if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                let path = entry.path();
                if path.to_str().is_none() {
                    skipped += 1;
                } else if supported(&path) {
                    paths.push(path);
                }
            }
        }
    }
    paths.sort_unstable_by(|a, b| {
        natural(&a.to_string_lossy(), &b.to_string_lossy()).then_with(|| a.cmp(b))
    });
    Ok(Scan { paths, skipped })
}
