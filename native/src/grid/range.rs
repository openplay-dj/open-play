use super::{Grid, Phase, estimate};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BpmRange {
    pub min: u16,
    pub max: u16,
}

impl Default for BpmRange {
    fn default() -> Self {
        Self { min: 70, max: 190 }
    }
}

impl BpmRange {
    pub fn valid(self) -> bool {
        30 <= self.min && self.min < self.max && self.max <= 300
    }

    /// The search bounds select a pulse level. Real tempo changes may
    /// cross them locally, but each editable section must remain valid.
    pub fn analyze(self, samples: &[[f32; 2]], rate: u32) -> Option<Grid> {
        if !self.valid() {
            return None;
        }
        let grid = estimate(samples, rate, Phase::BassAttack, self)?;
        if self != Self::default()
            && !(f64::from(self.min)..=f64::from(self.max)).contains(&grid.bpm)
        {
            return None;
        }
        let valid = grid
            .anchors
            .iter()
            .all(|anchor| (30.0..=300.).contains(&(60. * rate as f64 / anchor.period)));
        valid.then_some(grid)
    }
}
