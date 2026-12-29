use super::super::Wave;
use super::*;

#[test]
fn recover_only_inactive_complete_stereo_frames() {
    let dir = std::env::temp_dir().join(format!("openplay-split-recovery-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let part = dir.join("Open Play 1798588520123 - 002.wav");
    let copy = dir.join("Open Play 1798588520123 - 002 - recovered.wav");
    let mut wave = Wave::create(&part, 48000).unwrap();
    wave.write(&[[0.25, -0.5]; 512]).unwrap();
    assert!(recover(&dir, &part).unwrap_err().contains("in use"));
    wave.file.write_all(&[0x01, 0x02]).unwrap();
    drop(wave);
    let original = fs::read(&part).unwrap();
    assert!(recover(&dir.join("other"), &part).is_err());
    assert!(!copy.exists());
    let result = recover(&dir, &part).unwrap();
    assert!(result.contains("512 extra"));
    let recovered = fs::read(&copy).unwrap();
    assert_eq!(&recovered[..44], &header(48000, 512));
    assert_eq!(&recovered[44..], &original[44..44 + 512 * 6]);
    assert_eq!(fs::read(&part).unwrap(), original);
    fs::write(&copy, b"preserve").unwrap();
    assert!(recover(&dir, &part).is_err());
    assert_eq!(fs::read(&copy).unwrap(), b"preserve");
    fs::remove_file(&copy).unwrap();
    fs::write(&part, recovered).unwrap();
    assert!(recover(&dir, &part).is_err());
    let mut invalid = original;
    invalid[34] = 16;
    fs::write(&part, invalid).unwrap();
    assert!(recover(&dir, &part).is_err());
    assert!(!copy.exists());
    fs::remove_dir_all(dir).unwrap();
}
