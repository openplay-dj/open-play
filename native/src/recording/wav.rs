// Disk-worker side only. Classic RIFF stores both byte counts in u32.
use std::{
    fs::File,
    io::{self, ErrorKind, Seek, SeekFrom, Write},
    path::Path,
};

const FRAME_BYTES: usize = 6;
const HEADER_BYTES: u64 = 44;
pub(super) const MAX_FRAMES: u64 = (u32::MAX as u64 - (HEADER_BYTES - 8)) / FRAME_BYTES as u64;

pub(crate) mod recovery;

fn header(rate: u32, frames: u64) -> [u8; 44] {
    let end = HEADER_BYTES + frames * FRAME_BYTES as u64;
    let mut header = *b"RIFF____WAVEfmt \x10\0\0\0\x01\0\x02\0________\x06\0\x18\0data____";
    header[4..8].copy_from_slice(&((end - 8) as u32).to_le_bytes());
    header[24..28].copy_from_slice(&rate.to_le_bytes());
    header[28..32].copy_from_slice(&(rate * FRAME_BYTES as u32).to_le_bytes());
    header[40..44].copy_from_slice(&((end - HEADER_BYTES) as u32).to_le_bytes());
    header
}

pub(super) struct Wave {
    file: File,
    rate: u32,
    frames: u64,
    interrupted: bool,
}

impl Wave {
    pub(super) fn create(path: &Path, rate: u32) -> io::Result<Self> {
        if rate == 0 || rate > u32::MAX / FRAME_BYTES as u32 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Invalid recording rate",
            ));
        }
        let mut wave = Self {
            file: File::create_new(path)?,
            rate,
            frames: 0,
            interrupted: false,
        };
        // A temporary session can share the recordings folder with the main app.
        wave.file.try_lock()?;
        wave.update_header()?;
        Ok(wave)
    }

    pub(super) fn write(&mut self, mut frames: &[[f32; 2]]) -> io::Result<()> {
        if frames.len() as u64 > MAX_FRAMES - self.frames {
            return Err(io::Error::new(
                ErrorKind::FileTooLarge,
                "WAV recording limit reached",
            ));
        }
        if self.interrupted {
            return Err(io::Error::other("Finalize the interrupted recording first"));
        }
        // Any failed write or seek leaves the cursor untrusted until finish().
        self.interrupted = true;
        let mut bytes = [0u8; FRAME_BYTES * 2048];
        while !frames.is_empty() {
            let until_checkpoint = self.rate as u64 - self.frames % self.rate as u64;
            let count = frames.len().min(2048).min(until_checkpoint as usize);
            let (block, tail) = frames.split_at(count);
            let encoded = &mut bytes[..count * FRAME_BYTES];
            for (&sample, dest) in block.iter().flatten().zip(encoded.chunks_exact_mut(3)) {
                // Signed 24-bit PCM maps -1 exactly and saturates +1 at 0x7fffff.
                let x = if sample.is_finite() {
                    sample.clamp(-1., 1.)
                } else {
                    0.
                };
                let pcm = ((x * 8_388_608.).round() as i32).min(8_388_607);
                dest.copy_from_slice(&pcm.to_le_bytes()[..3]);
            }
            self.file.write_all(encoded)?;
            self.frames += count as u64;
            if count as u64 == until_checkpoint {
                self.update_header()?;
                self.file.seek(SeekFrom::Start(self.end()))?;
            }
            frames = tail;
        }
        self.interrupted = false;
        Ok(())
    }

    fn end(&self) -> u64 {
        HEADER_BYTES + self.frames * FRAME_BYTES as u64
    }

    fn update_header(&mut self) -> io::Result<()> {
        let header = header(self.rate, self.frames);
        self.file.rewind()?;
        self.file.write_all(&header)?;
        self.file.flush()
    }

    pub(super) fn finish(mut self) -> io::Result<u64> {
        // On an interrupted write only fully committed blocks count.
        self.file.set_len(self.end())?;
        self.update_header()?;
        self.file.sync_all()?;
        Ok(self.frames)
    }
}

#[test]
fn wav_checkpoint_decodes_while_open_and_never_overwrites() {
    let path = std::env::temp_dir().join(format!("openplay-wav-check-{}.wav", std::process::id()));
    let mut wave = Wave::create(&path, 8000).unwrap();
    wave.write(&[[0.25, -0.5]; 8000]).unwrap();
    assert!(matches!(Wave::create(&path, 8000), Err(e) if e.kind() == ErrorKind::AlreadyExists));
    let checkpoint = crate::media::decode(&path);
    wave.write(&[[-2., 2.], [f32::NAN, f32::INFINITY]]).unwrap();
    wave.file.write_all(&[0xff, 0xff]).unwrap();
    assert_eq!(wave.finish().unwrap(), 8002);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let decoded = checkpoint.unwrap();
    assert_eq!(decoded.rate, 8000);
    assert_eq!(decoded.samples.len(), 8000);
    assert_eq!(decoded.samples[0], [0.25, -0.5]);
    assert_eq!(bytes.len(), 44 + 8002 * 6);
    assert_eq!(
        &bytes[44 + 8000 * 6..],
        &[0, 0, 128, 255, 255, 127, 0, 0, 0, 0, 0, 0]
    );
}
