use serde::{Deserialize, Deserializer, Serializer};
use std::sync::Arc;

pub fn serialize<S: Serializer>(bins: &[[f32; 3]], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(bins.iter().map(quantize))
}

pub fn deserialize<'de, D: Deserializer<'de>>(reader: D) -> Result<Arc<[[f32; 3]]>, D::Error> {
    let bins = Vec::<[u8; 3]>::deserialize(reader)?;
    if bins.len() > super::BINS {
        return Err(serde::de::Error::custom("Oversized library preview"));
    }
    Ok(bins
        .into_iter()
        .map(|bin| bin.map(|x| f32::from(x) / 255.0))
        .collect())
}

fn quantize(bin: &[f32; 3]) -> [u8; 3] {
    bin.map(|x| (x * 255.0).round() as u8)
}

pub(super) fn matches(previous: &[[f32; 3]], overview: &[[f32; 3]]) -> bool {
    previous
        .iter()
        .map(quantize)
        .eq(compact(overview).iter().map(quantize))
}

pub(super) fn compact(overview: &[[f32; 3]]) -> Arc<[[f32; 3]]> {
    let count = super::BINS.min(overview.len());
    (0..count)
        .map(|i| {
            let chunk = &overview[i * overview.len() / count..(i + 1) * overview.len() / count];
            let mut energy = [0.0; 3];
            for bin in chunk {
                for (total, value) in energy.iter_mut().zip(bin) {
                    if value.is_finite() {
                        *total += value.clamp(0.0, 1.0).powi(2);
                    }
                }
            }
            energy.map(|sum| (sum / chunk.len() as f32).sqrt())
        })
        .collect()
}

impl super::Row {
    pub(crate) fn matches_preview(&self, overview: &[[f32; 3]]) -> bool {
        !self.overview.is_empty() && matches(&self.overview, overview)
    }
}
