const MISSING: &str = "MIDI input unavailable. Refresh the list and choose again.";

#[cfg(target_os = "macos")]
pub(super) struct Presence {
    source: coremidi::Source,
    uid: u32,
}

#[cfg(target_os = "macos")]
impl Presence {
    pub(super) fn new(id: &str) -> Result<Self, String> {
        // midir identifies CoreMIDI sources by their unsigned unique ID.
        let selected = coremidi::Sources.into_iter().find_map(|source| {
            let uid = source.unique_id()?;
            (uid.to_string() == id).then_some(Self { source, uid })
        });
        selected
            .filter(Self::connected)
            .ok_or_else(|| MISSING.into())
    }

    pub(super) fn connected(&self) -> bool {
        // A replugged endpoint can have the same ID but a different handle.
        coremidi::Sources.into_iter().any(|source| source == self.source)
            && self.source.unique_id() == Some(self.uid)
            // Virtual sources may omit the offline property.
            && self.source.get_property::<bool>(&coremidi::Properties::offline()) != Ok(true)
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) struct Presence {
    client: midir::MidiInput,
    port: midir::MidiInputPort,
    name: String,
}

#[cfg(not(target_os = "macos"))]
impl Presence {
    pub(super) fn new(id: &str) -> Result<Self, String> {
        // Reuse a single enumeration client without subscribing to any packets.
        let client = midir::MidiInput::new("Open Play presence").map_err(|e| e.to_string())?;
        let port = client.find_port_by_id(id).ok_or(MISSING)?;
        let name = client.port_name(&port).map_err(|e| e.to_string())?;
        Ok(Self { client, port, name })
    }

    pub(super) fn connected(&self) -> bool {
        self.client.ports().contains(&self.port)
            && self
                .client
                .port_name(&self.port)
                .is_ok_and(|name| name == self.name)
    }
}
