use super::Studio;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PlatterSpeed {
    #[serde(rename = "33 RPM")]
    Rpm33 = 33,
    #[default]
    #[serde(rename = "45 RPM")]
    Rpm45 = 45,
}

impl Studio {
    pub fn begin_scratch(&mut self, d: usize) -> Option<f64> {
        if d >= self.count
            || self.held[d]
            || self.pending[d].is_some()
            || self.restore_summary().is_some()
        {
            return None;
        }
        self.cancel_autoplay(d);
        match self.audio.edit(|e| e.begin_scratch(d)) {
            Ok(position) => Some(position),
            Err(reason) => {
                self.message = reason.into();
                None
            }
        }
    }

    pub fn scratch_to(&self, d: usize, seconds: f64, velocity: f64) {
        self.audio
            .edit(|e| e.decks[d].scratch_to(seconds, velocity));
    }

    pub fn end_scratch(&mut self, d: usize) {
        self.scratch.forget(d);
        self.audio.edit(|e| {
            e.decks[d].end_scratch();
            e.transport_changed();
        });
    }
}
