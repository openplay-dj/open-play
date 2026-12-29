use std::thread::{Builder, JoinHandle};

// The studio owns accepted writes until completion. The drawing loop only
// collects finished jobs. Normal shutdown joins any that are still writing.
pub(super) struct Export(Option<JoinHandle<Result<String, String>>>);

impl Export {
    pub(super) fn start(
        name: &str,
        write: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) -> Result<Self, String> {
        let worker = Builder::new()
            .name(name.into())
            .spawn(write)
            .map_err(|error| format!("Cannot start export: {error}"))?;
        Ok(Self(Some(worker)))
    }

    pub(super) fn ready(&self) -> bool {
        self.0.as_ref().is_some_and(JoinHandle::is_finished)
    }

    pub(super) fn finish(mut self) -> Result<String, String> {
        self.join()
    }

    fn join(&mut self) -> Result<String, String> {
        self.0
            .take()
            .expect("export already collected")
            .join()
            .map_err(|_| "Export writer stopped.")?
    }
}

impl Drop for Export {
    fn drop(&mut self) {
        if self.0.is_some()
            && let Err(error) = self.join()
        {
            eprintln!("{error}");
        }
    }
}
