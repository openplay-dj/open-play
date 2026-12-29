use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("openplay-split-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn record(path: PathBuf, frames: &[Frame], limit: u64) -> Saved {
    let (mut out, input) = rtrb::RingBuffer::new(frames.len());
    out.push_entire_slice(frames).unwrap();
    let state = Progress::default();
    state
        .end
        .store(super::super::STOP, std::sync::atomic::Ordering::Release);
    run_with_limit(input, &state, path, 48_000, limit).unwrap()
}

#[test]
fn split_wav_joins_midpacket_and_exact_boundary_without_extra_file() {
    let folder = Folder::new("join");
    // Three 1,500-frame parts. The first packet carries 1,096 frames of part 3.
    let frames: Vec<_> = (0..4500)
        .map(|i| [i as f32 / 8192., -(i as f32) / 16384.])
        .collect();
    let reference = record(folder.0.join("reference.wav"), &frames, PART_FRAMES);
    assert_eq!(
        (reference.frames, reference.parts, reference.warning),
        (4500, 1, None)
    );
    let path = folder.0.join("set.wav");
    let saved = record(path.clone(), &frames, 1500);
    assert_eq!(saved.path, path);
    assert_eq!((saved.frames, saved.parts, saved.warning), (4500, 3, None));
    let mut joined = vec![];
    for name in ["set.wav", "set - 002.wav", "set - 003.wav"] {
        let bytes = fs::read(folder.0.join(name)).unwrap();
        assert_eq!(bytes.len(), 44 + 1500 * 6);
        assert_eq!(&bytes[40..44], &9000u32.to_le_bytes());
        joined.extend_from_slice(&bytes[44..]);
    }
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 4);
    assert_eq!(joined, &fs::read(reference.path).unwrap()[44..]);
}

#[test]
fn split_wav_collision_preserves_previous_parts_and_unrelated_file() {
    let folder = Folder::new("collision");
    let existing = folder.0.join("set - 003.wav");
    fs::write(&existing, b"keep").unwrap();
    let saved = record(folder.0.join("set.wav"), &[[0.25, -0.5]; 16], 7);
    assert_eq!((saved.frames, saved.parts), (14, 2));
    assert!(saved.warning.unwrap().contains("set - 003.wav"));
    assert_eq!(fs::read(existing).unwrap(), b"keep");
    for name in ["set.wav", "set - 002.wav"] {
        assert_eq!(fs::read(folder.0.join(name)).unwrap().len(), 44 + 7 * 6);
    }
}
