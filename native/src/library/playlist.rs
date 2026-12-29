//! Local UTF-8 playlists. Keep line order and repeats here. Crate membership
//! decides when to collapse duplicates. Never open a referenced music file.
use crate::studio::supported_audio;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{self, Component, Path, PathBuf},
};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;
const LIMIT: &str = "Playlist exceeds 8 MiB or 100,000 tracks.";
const HEADER: &str = "#EXTM3U\n";

fn local(value: &str) -> bool {
    !value.contains(char::is_control)
        && !value.starts_with("//")
        && !value.contains('\\')
        && !value.split('/').next().unwrap_or_default().contains(':')
        && !value.ends_with('/')
        && !value.ends_with("/.")
        && supported_audio(Path::new(value))
}

// Backup rows require absolute paths without "..". Resolve against the
// playlist directory lexically so disconnected volumes stay importable.
fn resolve(base: &Path, value: &str) -> Option<PathBuf> {
    if !local(value) {
        return None;
    }
    let mut resolved = PathBuf::new();
    for component in base.join(value).components() {
        match component {
            Component::ParentDir if !resolved.pop() => return None,
            Component::ParentDir | Component::CurDir => {}
            _ => resolved.push(component.as_os_str()),
        }
    }
    Some(resolved)
}

pub fn read(path: &Path) -> Result<Vec<PathBuf>, String> {
    let path = path::absolute(path).map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    if !(path.is_file() && (ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8"))) {
        return Err("Choose a local .m3u or .m3u8 playlist file.".into());
    }
    let base = path.parent().ok_or("Missing playlist directory.")?;
    let mut bytes = Vec::new();
    File::open(&path)
        .and_then(|file| file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
        .map_err(|e| format!("Cannot read playlist: {e}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(LIMIT.into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "Save the playlist as UTF-8 first.")?;
    let mut paths = Vec::new();
    let mut total = HEADER.len();
    for (i, line) in text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .lines()
        .enumerate()
    {
        if line.contains('\0') || line.starts_with("#EXT-X-") {
            return Err(format!("Invalid or streaming playlist on line {}.", i + 1));
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let source = resolve(base, line)
            .ok_or_else(|| format!("Line {} needs a local supported audio path.", i + 1))?;
        let name = source.to_str().ok_or("Track paths must be UTF-8.")?;
        total += name.len() + 1;
        if total > MAX_BYTES || paths.len() >= MAX_ENTRIES {
            return Err(LIMIT.into());
        }
        paths.push(source);
    }
    if paths.is_empty() {
        return Err("The playlist contains no tracks.".into());
    }
    Ok(paths)
}

pub fn write(path: &Path, paths: &[PathBuf]) -> Result<(), String> {
    if !path
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("m3u8"))
    {
        return Err("Save the playlist with a .m3u8 extension.".into());
    }
    if paths.is_empty() {
        return Err("Choose tracks to export.".into());
    }
    if paths.len() > MAX_ENTRIES {
        return Err(LIMIT.into());
    }
    let mut text = String::from(HEADER);
    for (i, source) in paths.iter().enumerate() {
        let name = source.to_str().ok_or("Track paths must be UTF-8.")?;
        if !source.is_absolute()
            || !local(name)
            || source.components().any(|c| c == Component::ParentDir)
        {
            return Err(format!(
                "Track {} needs an absolute local audio path.",
                i + 1
            ));
        }
        if text.len() + name.len() + 1 > MAX_BYTES {
            return Err(LIMIT.into());
        }
        text.push_str(name);
        text.push('\n');
    }
    // Exclusive create also works on removable filesystems without hard links.
    let mut file = File::create_new(path).map_err(|err| match err.kind() {
        io::ErrorKind::AlreadyExists => "Playlist already exists. Choose a new name.".to_string(),
        _ => format!("Cannot create playlist: {err}"),
    })?;
    if let Err(e) = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(format!("Cannot save playlist: {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_playlist_round_trip() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("openplay-m3u-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let original = root.join("original.M3U");
        let export = root.join("set.m3u8");
        fs::write(&original, "\u{feff}#EXTM3U\r\n#EXTINF:42,One\r\n../Álbum/one.FLAC\r\n./新 曲.wav\n/Volumes/Lost/A.mp3\n./新 曲.wav\n").unwrap();
        let tracks = read(&original)?;
        assert_eq!(
            tracks,
            [
                root.parent().unwrap().join("Álbum/one.FLAC"),
                root.join("新 曲.wav"),
                PathBuf::from("/Volumes/Lost/A.mp3"),
                root.join("新 曲.wav"),
            ]
        );
        write(&export, &tracks)?;
        assert!(write(&export, &tracks[..1]).is_err());
        assert_eq!(read(&export)?, tracks);
        assert!(write(&original, &tracks).is_err());
        assert_eq!(read(&original)?, tracks);
        fs::remove_dir_all(root).unwrap();
        Ok(())
    }

    #[test]
    fn invalid_playlist_rejected_before_publication() {
        let dir = std::env::temp_dir().join(format!("openplay-bad-m3u-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let source = dir.join("bad.m3u8");
        for bad in [
            "https://example.test/one.mp3",
            "file:///tmp/one.wav",
            "//host/set.flac",
            "x\0.mp3",
            "nested.m3u",
            "#EXT-X-VERSION:3",
        ] {
            fs::write(&source, format!("accepted.wav\n{bad}\n")).unwrap();
            assert!(read(&source).is_err(), "{bad}");
        }
        fs::write(&source, [0xff]).unwrap();
        assert!(read(&source).is_err());
        fs::write(&source, "a.wav\n".repeat(MAX_ENTRIES + 1)).unwrap();
        assert!(read(&source).is_err());
        fs::remove_file(&source).unwrap();
        for bad in ["../relative.mp3", "/tmp/bad\nname.wav", "/tmp/../one.mp3"] {
            assert!(write(&source, &[dir.join("first.mp3"), bad.into()]).is_err());
            assert!(!source.exists());
        }
        fs::remove_dir(dir).unwrap();
    }
}
