use super::{Buses, Deck, pitch};

impl Deck {
    pub(super) fn mix_preview(
        &mut self,
        buses: Buses<'_>,
        sample_rate: u32,
        scale: f64,
        poles: [f32; 2],
        peak: &mut f32,
    ) {
        let Some(track) = &self.track else { return };
        let pitch = pitch::Settings::new(self, sample_rate, scale);
        let step = self.rate * (1. + self.bend) * scale;
        for (i, frame) in buses.output.iter_mut().enumerate() {
            let audible = if self.scratch_only() {
                self.scratch
                    .sample([0.; 2], &track.samples, scale, sample_rate)
            } else if self.slice_preview() {
                self.roll
                    .preview(&track.samples, self.grid.as_deref(), step, pitch)
            } else {
                break;
            };
            self.mixer.mix(
                audible,
                frame,
                buses.phones.get_mut(i),
                buses.mix.get_mut(i),
                poles,
                peak,
            );
        }
    }
}
