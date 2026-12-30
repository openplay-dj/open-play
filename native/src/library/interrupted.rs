use super::*;

// Match only the exclusive scratch files produced by Library::write_atomic.
fn candidate(name: &str, prefix: &str) -> bool {
    let Some(tail) = name
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".tmp"))
    else {
        return false;
    };
    let (pid, suffix) = tail
        .split_once('.')
        .map_or((tail, None), |(pid, n)| (pid, Some(n)));
    let number = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|v| *v > 0 && s == v.to_string())
    };
    number(pid).is_some() && suffix.is_none_or(|s| number(s).is_some_and(|n| n <= 64))
}

impl Library {
    pub(crate) fn ensure_absent(&self) -> Result<(), String> {
        let path = self.file.as_ref().ok_or("Temporary library.")?;
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Cannot check the library. {e}")),
            Ok(_) => Err("A library has appeared. Reopen Open Play to load it.".into()),
        }
    }

    pub(crate) fn interrupted_saves(&self) -> Vec<PathBuf> {
        let Some(path) = &self.file else {
            return Vec::new();
        };
        if self.ensure_absent().is_err() {
            return Vec::new();
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            return Vec::new();
        };
        let Some(dir) = path.parent().and_then(|p| fs::read_dir(p).ok()) else {
            return Vec::new();
        };
        let prefix = format!("{name}.");
        let mut paths: Vec<_> = dir
            .flatten()
            .filter(|e| candidate(&e.file_name().to_string_lossy(), &prefix))
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .collect();
        paths.sort();
        paths
    }

    pub(crate) fn install_first(&mut self, current: &Self) -> Result<(), String> {
        current.ensure_absent()?;
        let path = current.file.as_ref().ok_or("Temporary library.")?;
        // Export validates the staged value and atomically publishes without
        // replacing anything that appeared between the check and publication.
        self.export_backup(path)?;
        self.file = Some(path.clone());
        Ok(())
    }
}
