use super::reader;
use sha2::{Digest, Sha256};
use std::path::Path;

// Preserve the library's existing identity format. It includes the source
// rate once, then every gapless decoded stereo frame in native f32 order.
#[derive(Default)]
pub(super) struct Fingerprint(Option<Sha256>);

impl Fingerprint {
    pub(super) fn push(&mut self, rate: u32, samples: &[[f32; 2]]) {
        let hash = self
            .0
            .get_or_insert_with(|| Sha256::new_with_prefix(rate.to_le_bytes()));
        hash.update(bytemuck::cast_slice::<[f32; 2], u8>(samples));
    }

    fn finish(self) -> [u8; 32] {
        self.0.expect("at least one PCM packet").finalize().into()
    }
}

pub fn sample_digest(rate: u32, samples: &[[f32; 2]]) -> [u8; 32] {
    let mut hash = Fingerprint::default();
    hash.push(rate, samples);
    hash.finish()
}

pub fn identity(path: &Path) -> Result<[u8; 32], String> {
    reader::with_file(path, |file, hint| {
        let mut hash = Fingerprint::default();
        reader::samples(file, hint, Some(&mut hash))?;
        Ok(hash.finish())
    })
}
