use super::Deck;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Division {
    #[default]
    Beat,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
}

impl Division {
    pub const ALL: [Self; 5] = [
        Self::Beat,
        Self::Half,
        Self::Quarter,
        Self::Eighth,
        Self::Sixteenth,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Beat => "1 beat",
            Self::Half => "1/2 beat",
            Self::Quarter => "1/4 beat",
            Self::Eighth => "1/8 beat",
            Self::Sixteenth => "1/16 beat",
        }
    }

    fn nearest(self, beat: f64) -> f64 {
        let divisions = match self {
            Self::Beat => 1.,
            Self::Half => 2.,
            Self::Quarter => 4.,
            Self::Eighth => 8.,
            Self::Sixteenth => 16.,
        };
        // Halfway ties go forward, including beats before the grid origin.
        (beat * divisions + 0.5).floor() / divisions
    }
}

impl Deck {
    pub fn mark_position(&self) -> f64 {
        let Some(grid) = self.grid.as_ref().filter(|_| self.quantize) else {
            return self.position;
        };
        let beat = self.division.nearest(grid.beat_at(self.position));
        grid.frame_at(beat).clamp(0., self.frames())
    }

    pub fn cue_position(&self) -> f64 {
        let mark = self.mark_position();
        // Loop Out may be the exclusive end. A cue must be playable.
        if mark < self.frames() {
            mark
        } else {
            self.position
        }
    }
}

#[cfg(test)]
#[test]
fn quantize_follows_local_grid_and_keeps_cue_playable() {
    use super::{Arc, tests::track};
    let mut d = Deck::default();
    d.load(track(8000, 120., |_| [0.; 2]));
    d.grid = Some(Arc::new(
        d.grid.as_ref().unwrap().warped([(8000., 150.)]).unwrap(),
    ));
    d.position = 9801.;
    d.cue_down();
    assert_eq!(d.position, 11200.);
    d.cue_down();
    assert!(d.auditioning());
    d.cue_up();
    d.position = 9801.;
    d.division = Division::Quarter;
    d.loop_in().unwrap();
    assert_eq!(d.pending_loop_in(), Some(9600.));
    d.position = 9900.;
    assert!(d.loop_out().is_err());
    d.toggle();
    d.position = 10820.;
    d.loop_out().unwrap();
    assert_eq!(d.loop_range(), Some((9600., 11200.)));
    assert_eq!(d.position, 10820.);
    d.pause();
    d.seek(0.999);
    assert_eq!(d.cue_position(), d.position);
    d.seek(0.15);
    d.division = Division::Beat;
    d.set_loop_beats(1).unwrap();
    d.toggle_loop().unwrap();
    assert_eq!(d.loop_range(), Some((4000., 8000.)));
    assert_eq!(d.position, 3600.);
    d.toggle_loop().unwrap();
    d.quantize = false;
    d.toggle_loop().unwrap();
    assert_eq!(d.loop_range(), Some((3600., 7600.)));
}
