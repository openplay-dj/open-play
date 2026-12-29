use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{io::Cursor, sync::Arc};
use symphonia::core::meta::{StandardVisualKey, Visual};

pub const SIDE: usize = 40;
const BYTES: usize = SIDE * SIDE * 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Cover(pub Arc<[u8]>);

impl Cover {
    pub fn from_visuals(visuals: &[Visual]) -> Option<Self> {
        let front = |v: &&Visual| v.usage == Some(StandardVisualKey::FrontCover);
        let other = |v: &&Visual| v.usage.is_none() || v.usage == Some(StandardVisualKey::Media);
        visuals
            .iter()
            .filter(front)
            .chain(visuals.iter().filter(other))
            .filter(|v| v.data.len() <= 8 * 1024 * 1024)
            .take(2)
            .find_map(|v| {
                std::panic::catch_unwind(|| Self::decode(&v.data))
                    .ok()
                    .flatten()
            })
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let format = image::guess_format(bytes).ok()?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
            return None;
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().ok()?;
        let small = image.thumbnail(SIDE as u32, SIDE as u32).into_rgb8();
        let mut square = image::RgbImage::new(SIDE as u32, SIDE as u32);
        let pad = |n: u32| (SIDE as i64 - i64::from(n)) / 2;
        image::imageops::replace(&mut square, &small, pad(small.width()), pad(small.height()));
        Some(Self(square.into_raw().into()))
    }
}

// Backups hold only fixed-size RGB pixels. Restoring one never invokes an image codec.
impl Serialize for Cover {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(&self.0))
    }
}
impl<'de> Deserialize<'de> for Cover {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        let mut bytes = [0u8; BYTES];
        if value.len() != BYTES / 3 * 4
            || STANDARD.decode_slice(value, &mut bytes).ok() != Some(BYTES)
        {
            return Err(serde::de::Error::custom("Invalid artwork thumbnail"));
        }
        Ok(Self(Arc::from(bytes.as_slice())))
    }
}

#[test]
fn artwork_skips_damaged_or_oversized_pictures() {
    use image::{DynamicImage, ImageFormat};
    let mut tiny = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(48, 64)
        .write_to(&mut tiny, ImageFormat::Png)
        .unwrap();
    let cover = Cover::decode(tiny.get_ref()).unwrap();
    assert_eq!(cover.0.len(), BYTES);
    assert!(Cover::decode(&tiny.get_ref()[..18]).is_none());
    let mut wide = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(4097, 5)
        .write_to(&mut wide, ImageFormat::Png)
        .unwrap();
    assert!(Cover::decode(wide.get_ref()).is_none());
    assert!(serde_json::from_str::<Cover>("\"aGVsbG8=\"").is_err());
}
