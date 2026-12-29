use super::{FRAME_BYTES, HEADER_BYTES, header};
use crate::recording::writer::PART_FRAMES;
use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Seek, Write},
    path::Path,
};

const WIDTH: u64 = FRAME_BYTES as u64;

fn original_name(stem: &str) -> bool {
    let Some(name) = stem.strip_prefix("Open Play ") else {
        return false;
    };
    let (stamp, part) = name
        .split_once(" - ")
        .map_or((name, None), |(s, p)| (s, Some(p)));
    stamp.len() == 13
        && stamp.bytes().all(|b| b.is_ascii_digit())
        && part.is_none_or(|p| {
            p.parse::<u32>()
                .is_ok_and(|n| n >= 2 && p == format!("{n:03}"))
        })
}

// Keep a read-only lock open from validation through publication. Each split
// has its own file, and writers claim theirs before emitting a header.
fn copy_take(path: &Path, destination: &Path) -> io::Result<u64> {
    let invalid = |why| io::Error::new(io::ErrorKind::InvalidData, why);
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() < HEADER_BYTES {
        return Err(invalid("Choose an Open Play WAV with a complete header."));
    }
    let mut source = File::open(path)?;
    source.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => io::Error::other("This recording is still in use."),
        TryLockError::Error(e) => e,
    })?;
    let before = source.metadata()?;
    let modified = before.modified()?;
    let mut bytes = [0; 44];
    source.read_exact(&mut bytes)?;
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let declared = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as u64 / WIDTH;
    let available = before.len() - HEADER_BYTES;
    let frames = available / WIDTH;
    if rate == 0
        || rate.checked_mul(FRAME_BYTES as u32).is_none()
        || declared > PART_FRAMES
        || !declared.is_multiple_of(u64::from(rate))
        || bytes != header(rate, declared)
        || frames > PART_FRAMES
        || available > (declared + u64::from(rate)) * WIDTH
    {
        return Err(invalid(
            "This file is not an interrupted Open Play recording.",
        ));
    }
    if frames <= declared {
        return Err(invalid("No extra complete frames to recover."));
    }
    if destination.try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "A recovered copy already exists.",
        ));
    }

    // Write only whole stereo samples. A failed copy must never appear as a
    // finished recording or replace a competing recovery.
    let temp = destination.with_added_extension(format!("{}.tmp", std::process::id()));
    let mut output = File::create_new(&temp)?;
    let result = (|| {
        output.write_all(&header(rate, frames))?;
        let size = frames * WIDTH;
        if io::copy(&mut (&mut source).take(size), &mut output)? != size {
            return Err(invalid("The recording was truncated while reading."));
        }
        output.sync_all()?;
        drop(output);
        source.rewind()?;
        let mut current = [0; 44];
        source.read_exact(&mut current)?;
        let after = source.metadata()?;
        if bytes != current || after.len() != before.len() || after.modified()? != modified {
            return Err(invalid(
                "The recording changed. Wait until it is no longer in use.",
            ));
        }
        fs::hard_link(&temp, destination)?;
        Ok(frames - declared)
    })();
    let _ = fs::remove_file(temp);
    result
}

pub(crate) fn recover(folder: &Path, path: &Path) -> Result<String, String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if path.parent() != Some(folder)
        || path.extension().is_none_or(|ext| ext != "wav")
        || !original_name(stem)
    {
        return Err("Choose an original Open Play WAV from the Recordings folder.".into());
    }
    let name = format!("{stem} - recovered.wav");
    let extra =
        copy_take(path, &folder.join(&name)).map_err(|err| format!("Cannot recover WAV. {err}"))?;
    Ok(format!("Recovered {extra} extra frames in {name}"))
}

#[cfg(test)]
mod tests;
