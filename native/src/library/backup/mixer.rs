use crate::engine::MixerSettings;
use serde::{Deserialize, Deserializer, Serialize};

// Keep presence information in the library reader, never in the audio engine.
// Startup uses native defaults. Restoring an old backup keeps omitted gains.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(transparent)]
pub struct StoredMixer {
    pub settings: MixerSettings,
    #[serde(skip)]
    missing_volume: bool,
    #[serde(skip)]
    missing_db: bool,
    #[serde(skip)]
    missing_headroom: bool,
}

impl Default for StoredMixer {
    fn default() -> Self {
        Self {
            settings: MixerSettings::default(),
            missing_volume: true,
            missing_db: true,
            missing_headroom: true,
        }
    }
}

impl StoredMixer {
    pub(super) fn restore_gains(&mut self, live: MixerSettings) {
        if self.missing_volume {
            self.settings.master_volume = live.master_volume;
        }
        if self.missing_db {
            self.settings.master_db = live.master_db;
        }
        if self.missing_headroom {
            self.settings.master_headroom = live.master_headroom;
        }
        self.missing_headroom = false;
        self.missing_volume = false;
        self.missing_db = false;
    }
}

impl<'de> Deserialize<'de> for StoredMixer {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        // Only omission is legacy. An explicit null must still fail validation.
        fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
            reader: D,
        ) -> Result<Option<T>, D::Error> {
            T::deserialize(reader).map(Some)
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default, deserialize_with = "present")]
            master_volume: Option<f32>,
            #[serde(default, deserialize_with = "present")]
            master_db: Option<f32>,
            #[serde(default, deserialize_with = "present")]
            master_headroom: Option<bool>,
            #[serde(flatten)]
            other: MixerSettings,
        }
        let fields = Fields::deserialize(reader)?;
        let mut settings = fields.other;
        settings.master_volume = fields.master_volume.unwrap_or(settings.master_volume);
        settings.master_db = fields.master_db.unwrap_or(settings.master_db);
        settings.master_headroom = fields.master_headroom.unwrap_or(settings.master_headroom);
        Ok(Self {
            settings,
            missing_volume: fields.master_volume.is_none(),
            missing_db: fields.master_db.is_none(),
            missing_headroom: fields.master_headroom.is_none(),
        })
    }
}
