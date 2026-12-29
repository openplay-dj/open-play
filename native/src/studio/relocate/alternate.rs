use super::*;
use std::io::ErrorKind;

pub(super) struct Verified {
    index: usize,
    source: usize,
    digest: [u8; 32],
    revision: u64,
}

pub(in crate::studio) fn missing(path: &Path) -> bool {
    path.metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

impl Studio {
    fn alternate_ready(&self, index: usize) -> Result<(), String> {
        if self.relocation.running() || self.job.as_ref().is_some_and(|job| job.index == index) {
            return Err("Wait for the current file check to finish.".into());
        }
        let row = self
            .library
            .rows
            .get(index)
            .ok_or("Choose a library track.")?;
        if self.save_error.is_some() {
            return Err("Retry the library save before changing file references.".into());
        }
        if row.pcm_sha256.is_none() {
            return Err("Prepare the track before choosing a fallback.".into());
        }
        Ok(())
    }

    pub fn use_alternate(&mut self, index: usize, source: usize) -> Result<(), String> {
        self.alternate_ready(index)?;
        let original = &self.library.rows[index];
        let copy = self
            .library
            .rows
            .get(source)
            .ok_or("Choose a matching track.")?;
        if index == source
            || original.alternate.is_some()
            || copy.alternate.is_some()
            || original.pcm_sha256 != copy.pcm_sha256
        {
            return Err("Choose a separate matching file without a fallback.".into());
        }
        let check = Verified {
            index,
            source,
            digest: original.pcm_sha256.ok_or("Missing fingerprint.")?,
            revision: self.library.path_revision,
        };
        let original = original.path.clone();
        let copy = copy.path.clone();
        self.relocation
            .start("Verifying fallback", move |progress, tx| {
                if !missing(&original) {
                    return Err(
                        "The original is not missing. Retry it before choosing a fallback.".into(),
                    );
                }
                if media::identity(&copy).map_err(|e| format!("Cannot verify fallback · {e}"))?
                    != check.digest
                {
                    return Err("Different audio. The saved fallback candidate has changed.".into());
                }
                if !missing(&original) {
                    return Err("The original returned. Retry the original file.".into());
                }
                progress.checked.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send(Event::Alternate(check));
                Ok(())
            })
    }

    pub(super) fn finish_alternate(&mut self, check: Verified) -> Result<String, String> {
        let Verified {
            index,
            source,
            digest,
            revision,
        } = check;
        if self.library.path_revision != revision
            || self.library.rows[index].pcm_sha256 != Some(digest)
            || self.relocation.touched.contains(&index)
            || self.job.as_ref().is_some_and(|job| job.index == index)
            || self.save_error.is_some()
        {
            return Err("Library changed during verification. Review the fallback again.".into());
        }
        self.library.set_alternate(index, Some(source))?;
        self.source_status(index, false);
        self.mark_settings_dirty();
        Ok(format!(
            "Track #{} can use #{} while its original is missing.",
            index + 1,
            source + 1
        ))
    }

    pub fn undo_alternate(&mut self, index: usize) -> Result<(), String> {
        self.alternate_ready(index)?;
        if self.library.rows[index].alternate.is_none() {
            return Err("This track has no fallback.".into());
        }
        self.library.set_alternate(index, None)?;
        self.mark_settings_dirty();
        self.source_status(index, true);
        self.request_preview(index);
        self.relocation.status = format!(
            "Fallback removed for #{}. Future loads use the original file.",
            index + 1
        );
        Ok(())
    }
}
