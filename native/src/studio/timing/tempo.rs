use super::Timing;

impl Timing {
    pub fn base_bpm(&self, detected: Option<f64>) -> Option<f64> {
        self.fixed
            .or_else(|| detected.map(|bpm| bpm * self.detected_scale.unwrap_or(1.)))
    }

    pub fn scale_base(&self, detected: Option<f64>, double: bool) -> Option<Self> {
        let factor = if double { 2. } else { 0.5 };
        let bpm = self.base_bpm(detected)? * factor;
        if !(30.0..=300.).contains(&bpm) {
            return None;
        }
        let mut next = self.clone();
        if self.fixed.is_some() {
            next.fixed = Some(bpm);
        } else {
            let scale = self.detected_scale.unwrap_or(1.) * factor;
            next.detected_scale = (scale != 1.).then_some(scale);
        }
        next.valid().then_some(next)
    }
}
