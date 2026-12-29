use serde::{Deserialize, Serialize};
use symphonia::core::{
    formats::FormatReader,
    meta::{StandardTagKey, Value},
    probe::ProbedMetadata,
};

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub genre: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub library_genre: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub composer: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub grouping: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub remixer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    // A library note survives reanalysis and does not override embedded tags.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rating_emoji: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub whitelabel: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edits: Option<[String; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<super::artwork::Cover>,
}

impl Tags {
    pub fn genre(&self) -> &str {
        if self.library_genre.is_empty() {
            &self.genre
        } else {
            &self.library_genre
        }
    }
    pub fn title(&self) -> &str {
        self.edits.as_ref().map_or(&self.title, |v| &v[0])
    }
    pub fn artist(&self) -> &str {
        self.edits.as_ref().map_or(&self.artist, |v| &v[1])
    }
    pub fn album(&self) -> &str {
        self.edits.as_ref().map_or(&self.album, |v| &v[2])
    }
    pub fn set_edits(&mut self, values: [String; 3]) {
        self.edits =
            (values.each_ref() != [&self.title, &self.artist, &self.album]).then_some(values);
    }
    pub fn with_edits_from(&self, previous: &Self) -> Self {
        Self {
            edits: previous.edits.clone(),
            comment: previous.comment.clone(),
            rating: previous.rating,
            library_genre: previous.library_genre.clone(),
            rating_emoji: previous.rating_emoji.clone(),
            whitelabel: previous.whitelabel.clone(),
            ..self.clone()
        }
    }
    pub fn valid_field(value: &str) -> bool {
        value.chars().count() <= 512 && !value.contains(char::is_control)
    }
    pub fn valid_edits(&self) -> bool {
        Self::valid_field(&self.comment)
            && [
                &self.rating_emoji,
                &self.whitelabel,
                &self.library_genre,
                &self.genre,
                &self.composer,
                &self.grouping,
                &self.label,
                &self.remixer,
            ]
            .into_iter()
            .all(|v| Self::valid_field(v))
            && self.year.is_none_or(|y| (1000..=9999).contains(&y))
            && self.rating.is_none_or(|stars| (1..=5).contains(&stars))
            && self
                .edits
                .as_ref()
                .is_none_or(|fields| fields.iter().all(|v| Self::valid_field(v)))
    }
}

pub fn read(format: &mut dyn FormatReader, metadata: &mut ProbedMetadata) -> Tags {
    let mut tags = Tags::default();
    let mut album_artist = String::new();
    // The probe can find a leading ID3 tag before the container reader starts.
    for mut log in [metadata.get(), Some(format.metadata())]
        .into_iter()
        .flatten()
    {
        let Some(revision) = log.skip_to_latest() else {
            continue;
        };
        if tags.cover.is_none() {
            tags.cover = super::artwork::Cover::from_visuals(revision.visuals());
        }
        for tag in revision.tags() {
            let target = match tag.std_key {
                Some(StandardTagKey::Genre) => &mut tags.genre,
                Some(StandardTagKey::ContentGroup) => &mut tags.grouping,
                Some(StandardTagKey::Label) => &mut tags.label,
                Some(StandardTagKey::Remixer) => &mut tags.remixer,
                Some(StandardTagKey::Composer) => &mut tags.composer,
                Some(
                    StandardTagKey::Date
                    | StandardTagKey::ReleaseDate
                    | StandardTagKey::OriginalDate,
                ) => {
                    if tags.year.is_none()
                        && let Value::String(date) = &tag.value
                    {
                        tags.year = date
                            .trim()
                            .get(..4)
                            .and_then(|v| v.parse().ok())
                            .filter(|v| (1000..=9999).contains(v));
                    }
                    continue;
                }
                Some(StandardTagKey::TrackTitle) => &mut tags.title,
                Some(StandardTagKey::Artist) => &mut tags.artist,
                Some(StandardTagKey::AlbumArtist) => &mut album_artist,
                Some(StandardTagKey::Album) => &mut tags.album,
                _ => continue,
            };
            if target.is_empty()
                && let Value::String(value) = &tag.value
            {
                // Bound stored text and keep control characters out of single-line labels.
                let clean: String = value
                    .chars()
                    .take(512)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                *target = clean.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
    }
    if tags.artist.is_empty() {
        tags.artist = album_artist;
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use symphonia::core::{io::MediaSourceStream, probe::Hint};

    #[test]
    fn reads_title_artist_and_album_from_wave_info() {
        let mut info = b"INFO".to_vec();
        for (key, text) in [
            (b"INAM", "Test\ntrack"),
            (b"IART", "Música"),
            (b"IPRD", "Record"),
            (b"IGNR", "Deep House"),
            (b"IMUS", "M. Composer"),
            (b"ICRD", "1997-12-03"),
        ] {
            info.extend(key);
            info.extend(((text.len() + 1) as u32).to_le_bytes());
            info.extend(text.as_bytes());
            info.push(0);
            if !info.len().is_multiple_of(2) {
                info.push(0);
            }
        }
        let mut wav = b"RIFF".to_vec();
        wav.extend((46 + info.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(32000u32.to_le_bytes());
        wav.extend(64000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0LIST");
        wav.extend((info.len() as u32).to_le_bytes());
        wav.extend(info);
        wav.extend(b"data\x02\0\0\0\0\0");
        let source = MediaSourceStream::new(Box::new(Cursor::new(wav)), Default::default());
        let mut probed = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                source,
                &Default::default(),
                &Default::default(),
            )
            .unwrap();
        let tags = read(probed.format.as_mut(), &mut probed.metadata);
        assert_eq!(tags.title, "Test track");
        assert_eq!(tags.artist, "Música");
        assert_eq!(tags.album, "Record");
        assert_eq!(tags.genre, "Deep House");
        assert_eq!(tags.composer, "M. Composer");
        assert_eq!(tags.year, Some(1997));
    }
}
