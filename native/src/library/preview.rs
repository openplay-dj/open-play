use serde::{Deserialize, Deserializer, Serializer};

pub fn serialize<S: Serializer>(bins: &[[f32; 3]], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        bins.iter()
            .map(|bin| bin.map(|x| (x * 255.0).round() as u8)),
    )
}

pub fn deserialize<'de, D: Deserializer<'de>>(reader: D) -> Result<Vec<[f32; 3]>, D::Error> {
    let bins = Vec::<[u8; 3]>::deserialize(reader)?;
    if bins.len() > super::BINS {
        return Err(serde::de::Error::custom("Oversized library preview"));
    }
    Ok(bins
        .into_iter()
        .map(|bin| bin.map(|x| f32::from(x) / 255.0))
        .collect())
}
