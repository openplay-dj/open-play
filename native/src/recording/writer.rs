use super::{Frame, Progress, Saved, wav};
use rtrb::Consumer;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Acquire},
    time::Duration,
};

// Decimal 2 GB, including the header and both 24-bit channels.
pub(super) const PART_FRAMES: u64 = (2_000_000_000 - 44) / 6;

pub(super) fn run(
    input: Consumer<Frame>,
    state: Arc<Progress>,
    path: PathBuf,
    rate: u32,
) -> Result<Saved, String> {
    run_with_limit(input, &state, path, rate, PART_FRAMES)
}

fn part_path(first: &Path, part: u32) -> PathBuf {
    if part == 1 {
        return first.to_owned();
    }
    let mut name = first.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" - {part:03}.wav"));
    first.with_file_name(name)
}

fn run_with_limit(
    mut input: Consumer<Frame>,
    state: &Progress,
    path: PathBuf,
    rate: u32,
    limit: u64,
) -> Result<Saved, String> {
    debug_assert!((1..=wav::MAX_FRAMES).contains(&limit));
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .map_err(|e| format!("Cannot prepare {}: {e}", folder.display()))?;
    }
    let mut saved = Saved {
        path,
        frames: 0,
        parts: 0,
        warning: None,
    };
    let mut buffer = [[0.; 2]; 4096];
    let mut current = None;
    let mut room = 0;
    let mut destination = PathBuf::new();
    let warning = 'receive: loop {
        // Acquire the stop signal before checking for a final partial packet.
        let end = state.end.load(Acquire);
        let (ready, _) = input.pop_partial_slice(&mut buffer);
        if !ready.is_empty() {
            let mut pending: &[Frame] = ready;
            while !pending.is_empty() {
                // Never open a trailing part just because the last packet filled one.
                if current.is_none() {
                    destination = part_path(&saved.path, saved.parts + 1);
                    match wav::Wave::create(&destination, rate) {
                        Ok(wave) => current = Some(wave),
                        Err(e) => {
                            break 'receive Some(format!(
                                "Cannot open {}: {e}",
                                destination.display()
                            ));
                        }
                    }
                    room = limit;
                }
                let (block, tail) = pending.split_at(pending.len().min(room as usize));
                if let Err(e) = current.as_mut().unwrap().write(block) {
                    break 'receive Some(format!(
                        "Recording interrupted writing {}: {e}",
                        destination.display()
                    ));
                }
                room -= block.len() as u64;
                pending = tail;
                if room == 0
                    && let Err(error) = finish(&mut saved, current.take(), &destination)
                {
                    break 'receive Some(error);
                }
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
    saved.warning = match finish(&mut saved, current, &destination) {
        Ok(()) => warning,
        Err(e) => Some(match warning {
            Some(reason) => format!("{reason} {e}"),
            None => e,
        }),
    };
    if saved.frames == 0 {
        return Err(format!(
            "{} No frames captured in {}.",
            saved
                .warning
                .as_deref()
                .unwrap_or("Stopped before the first block."),
            saved.path.display()
        ));
    }
    if state.clipped.load(Acquire) {
        let warning = saved.warning.get_or_insert_with(String::new);
        if !warning.is_empty() {
            warning.push(' ');
        }
        warning.push_str("Recording clipped. Lower Rec gain for the next take.");
    }
    Ok(saved)
}

// Only finalized audio contributes to the reported duration, including after
// a failed write. A failure in a later file never discards earlier parts.
fn finish(saved: &mut Saved, current: Option<wav::Wave>, path: &Path) -> Result<(), String> {
    if let Some(file) = current {
        let frames = file
            .finish()
            .map_err(|err| format!("Could not finalize {}: {err}", path.display()))?;
        if frames > 0 {
            saved.frames += frames;
            saved.parts += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
