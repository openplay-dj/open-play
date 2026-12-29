use crate::library::Row;
use std::{fs, path::Path, sync::Arc};

/// Called on the manual decoder worker. The path index alone cannot distinguish
/// another name for an owned file from a separate copy with identical samples.
pub(super) fn validate(index: usize, candidate: &Path, rows: &[Arc<Row>]) -> Result<(), String> {
    if !Row::backup_path(candidate) {
        return Err("Select the original file directly so its path can be backed up.".into());
    }
    let file = fs::metadata(candidate).map_err(|e| format!("Cannot locate audio file: {e}"))?;
    if !file.is_file() {
        return Err("Choose a local audio file.".into());
    }
    #[cfg(unix)]
    let owned = |path: &Path| {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(path).is_ok_and(|other| other.dev() == file.dev() && other.ino() == file.ino())
    };
    #[cfg(not(unix))]
    let owned = {
        let target =
            fs::canonicalize(candidate).map_err(|e| format!("Cannot resolve track: {e}"))?;
        move |path: &Path| fs::canonicalize(path).is_ok_and(|p| p == target)
    };
    if rows
        .iter()
        .enumerate()
        .any(|(i, row)| i != index && (row.path == candidate || owned(&row.path)))
    {
        return Err("That file is already in the library. Choose the moved original.".into());
    }
    Ok(())
}
