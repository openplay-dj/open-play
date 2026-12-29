use super::{Frame, Progress, Saved, wav};
use rtrb::Consumer;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Acquire},
    time::Duration,
};

pub(super) fn run(
    mut input: Consumer<Frame>,
    state: Arc<Progress>,
    path: PathBuf,
    rate: u32,
) -> Result<Saved, String> {
    let mut file = (|| {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        wav::Wave::create(&path, rate)
    })()
    .map_err(|err| format!("Cannot open {}: {err}", path.display()))?;
    let mut buffer = [[0.; 2]; 4096];
    let mut written = 0;
    let warning = loop {
        // Acquire the stop signal before checking for a final partial packet.
        let end = state.end.load(Acquire);
        let (ready, _) = input.pop_partial_slice(&mut buffer);
        if !ready.is_empty() {
            let room = (wav::MAX_FRAMES - written).min(ready.len() as u64);
            if let Err(e) = file.write(&ready[..room as usize]) {
                break Some(format!("Recording interrupted during write: {e}"));
            }
            written += room;
            if written == wav::MAX_FRAMES {
                break Some("WAV file size limit reached.".into());
            }
            continue;
        }
        match end {
            super::LIVE => std::thread::park_timeout(Duration::from_millis(10)),
            super::STOP => break None,
            super::LOST => break Some("Audio output was disconnected.".into()),
            super::RATE_CHANGE => break Some("Sample rate changed during recording.".into()),
            _ => break Some("Storage could not keep up. Saved the uninterrupted prefix.".into()),
        }
    };
    let frames = file
        .finish()
        .map_err(|err| format!("Could not finalize {}: {err}", path.display()))?;
    if frames == 0 {
        return Err(format!(
            "{} No frames captured in {}.",
            warning
                .as_deref()
                .unwrap_or("Stopped before the first block."),
            path.display()
        ));
    }
    Ok(Saved {
        path,
        frames,
        warning,
    })
}
