use super::{Deck, Engine};

#[derive(Default)]
pub(super) struct Bends {
    hand: f64,
    wheel: f64,
    remaining: f64,
}

impl Deck {
    fn combine_bends(&mut self) {
        self.bend = (self.jog.hand + self.jog.wheel).clamp(-0.08, 0.08);
    }

    pub fn set_hand_bend(&mut self, value: f64) {
        self.jog.hand = if value.is_finite() { value } else { 0. };
        self.combine_bends();
    }

    pub fn set_wheel_bend(&mut self, value: f64, remaining_seconds: f64) {
        if value.is_finite()
            && value != 0.
            && remaining_seconds.is_finite()
            && remaining_seconds > 0.
        {
            self.jog.wheel = value;
            self.jog.remaining = remaining_seconds.min(0.150);
        } else {
            self.jog.wheel = 0.;
            self.jog.remaining = 0.;
        }
        self.combine_bends();
    }

    pub fn clear_bends(&mut self) {
        self.jog = Bends::default();
        self.bend = 0.;
    }
}

impl Engine {
    // Split the shared beat clock and all buses at the first wheel release.
    // The audio thread therefore returns to nominal even if the UI stalls.
    pub(super) fn bend_block_size(&self, mut frames: usize, hz: u32) -> usize {
        for deck in &self.decks {
            if deck.jog.remaining > 0. {
                let left = (deck.jog.remaining * f64::from(hz)).round() as usize;
                frames = frames.min(left.max(1));
            }
        }
        frames
    }

    pub(super) fn advance_bends(&mut self, frames: usize, hz: u32) {
        for deck in &mut self.decks {
            if deck.jog.remaining > 0. {
                let left = deck.jog.remaining * f64::from(hz) - frames as f64;
                if left < 0.5 {
                    deck.set_wheel_bend(0., 0.);
                } else {
                    deck.jog.remaining = left / f64::from(hz);
                }
            }
        }
    }
}

#[test]
fn wheel_deadlines_preserve_hand_and_sync() {
    let mut engine = Engine::default();
    let track = super::tests::track(48_000, 120., |_| [0.125; 2]);
    for deck in &mut engine.decks[..2] {
        deck.load(track.clone());
        deck.toggle();
    }
    engine.sync(1).unwrap();
    let [a, b, _, _] = &mut engine.decks;
    a.set_wheel_bend(-0.024, 131. / 48_000.);
    b.set_hand_bend(0.04);
    b.set_wheel_bend(0.064, 333. / 48_000.);
    assert_eq!(b.bend, 0.08);
    engine.render(&mut [[0.; 2]; 512], 48_000);
    let [a, b, _, _] = &mut engine.decks;
    assert_eq!((a.bend, b.bend), (0., 0.04));
    assert!((a.position - (512. - 131. * 0.024)).abs() < 1e-6);
    assert!((b.position - (512. * 1.04 + 333. * 0.04)).abs() < 1e-6);
    assert!(b.synced && (b.rate - 1.).abs() < 1e-6);
    b.set_wheel_bend(-0.024, 0.15);
    b.pause();
    b.set_hand_bend(0.);
    assert_eq!(b.bend, 0.);
}
