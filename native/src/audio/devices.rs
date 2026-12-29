use cpal::traits::{DeviceTrait, HostTrait};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Device {
    pub name: String,
    pub rate: u32,
    pub stereo: bool,
    pub cue: bool,
}

// Keep duplicates ambiguous even if one of them cannot report its current format.
fn by_name<T>(devices: impl Iterator<Item = (String, T)>) -> BTreeMap<String, Option<T>> {
    let mut names = BTreeMap::new();
    for (name, device) in devices {
        if !name.trim().is_empty() {
            names
                .entry(name)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(device));
        }
    }
    names
}

fn outputs(host: &cpal::Host) -> Result<BTreeMap<String, Option<cpal::Device>>, String> {
    let devices = host.output_devices().map_err(|e| e.to_string())?;
    Ok(by_name(
        devices.filter_map(|device| Some((device.name().ok()?, device))),
    ))
}

fn describe(device: &cpal::Device, name: String) -> Result<Device, String> {
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = default.sample_rate();
    if rate.0 == 0 {
        return Err("The audio device reported a zero sample rate.".into());
    }
    let mut info = Device {
        name,
        rate: rate.0,
        stereo: false,
        cue: false,
    };
    let mut accept = |channels| match channels {
        2 => info.stereo = true,
        4 => info.cue = true,
        _ => {}
    };
    if default.sample_format() == cpal::SampleFormat::F32 {
        accept(default.channels());
    }
    if let Ok(configs) = device.supported_output_configs() {
        for config in configs {
            if config.sample_format() == cpal::SampleFormat::F32
                && let Some(supported) = config.try_with_sample_rate(rate)
            {
                accept(supported.channels());
            }
        }
    }
    Ok(info)
}

pub(crate) fn list() -> Result<Vec<Device>, String> {
    let outputs = outputs(&cpal::default_host())?;
    let devices: Vec<_> = outputs
        .into_iter()
        .filter_map(|(name, device)| describe(&device?, name).ok())
        .filter(|device| device.stereo || device.cue)
        .collect();
    if devices.is_empty() {
        return Err(
            "Connect a uniquely named stereo or four-channel f32 output and scan again.".into(),
        );
    }
    Ok(devices)
}

fn pinned<T>(mut devices: BTreeMap<String, Option<T>>, name: &str) -> Result<T, String> {
    match devices.remove(name) {
        Some(Some(device)) => Ok(device),
        Some(None) => Err("Multiple outputs share this name. Rename one and scan again.".into()),
        None => {
            Err("The selected audio output is unavailable. Reconnect it and scan again.".into())
        }
    }
}

impl Device {
    fn channels(&self, selected: Option<&Self>, cue: bool) -> Result<u16, String> {
        if selected.is_some_and(|expected| self != expected) {
            return Err("Audio output changed. Scan again and check the rate and channels.".into());
        }
        match cue {
            true if self.cue => Ok(4),
            false if self.stereo => Ok(2),
            true => Err(
                "Cue output requires a four-channel f32 device at its current sample rate.".into(),
            ),
            false => {
                Err("The output device needs stereo f32 support at its current sample rate.".into())
            }
        }
    }
}

pub(super) fn resolve(
    selected: Option<&Device>,
    cue: bool,
) -> Result<(cpal::Device, cpal::StreamConfig, Device), String> {
    let host = cpal::default_host();
    let (device, name) = if let Some(selected) = selected {
        (
            pinned(outputs(&host)?, &selected.name)?,
            selected.name.clone(),
        )
    } else {
        let device = host
            .default_output_device()
            .ok_or("No audio output device found.")?;
        let name = device.name().map_err(|e| e.to_string())?;
        // CPAL 0.16 only installs the Core Audio disconnect listener on explicit devices.
        #[cfg(target_os = "macos")]
        let device = pinned(outputs(&host)?, &name)?;
        (device, name)
    };
    let info = describe(&device, name)?;
    let config = cpal::StreamConfig {
        channels: info.channels(selected, cue)?,
        sample_rate: cpal::SampleRate(info.rate),
        buffer_size: cpal::BufferSize::Default,
    };
    Ok((device, config, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_output_refuses_ambiguous_missing_or_changed_routes() {
        let names =
            || by_name([("Desk".into(), 1), ("Desk".into(), 2), ("Phones".into(), 3)].into_iter());
        assert!(pinned(names(), "Desk").is_err());
        assert!(pinned(names(), "Gone").is_err());
        assert_eq!(pinned(names(), "Phones"), Ok(3));

        let selected = Device {
            name: "Phones".into(),
            rate: 48_000,
            stereo: false,
            cue: true,
        };
        assert_eq!(selected.channels(Some(&selected), true), Ok(4));
        assert!(selected.channels(Some(&selected), false).is_err());
        let mut current = selected.clone();
        current.rate = 44_100;
        assert!(current.channels(Some(&selected), true).is_err());
        current.rate = selected.rate;
        current.stereo = true;
        assert!(current.channels(Some(&selected), true).is_err());
        current.cue = false;
        assert!(current.channels(Some(&current), true).is_err());
        assert_eq!(current.channels(Some(&current), false), Ok(2));
    }
}
