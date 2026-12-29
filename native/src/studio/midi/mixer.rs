use crate::engine::Engine;

#[derive(Default)]
pub(super) struct Mixer {
    channels: [[Pickup; 6]; 4],
    cross: Pickup,
}

#[derive(Default)]
struct Pickup {
    last: Option<(u8, f32)>,
    caught: bool,
}

impl Pickup {
    fn apply(
        &mut self,
        current: &mut f32,
        raw: u8,
        target: f32,
        value: f32,
        hint: &'static str,
    ) -> Result<(), &'static str> {
        // A software edit invalidates both ownership and the previous side
        // of the crossing. An old controller position cannot claim the edit.
        let previous = self.last.filter(|(_, expected)| *expected == *current);
        let crossed = previous.is_some_and(|(before, _)| {
            (f32::from(before) - target) * (f32::from(raw) - target) <= 0.
        });
        self.caught = (self.caught && previous.is_some())
            || crossed
            || (f32::from(raw) - target).abs() <= 0.50001;
        if self.caught {
            *current = value;
        }
        self.last = Some((raw, *current));
        self.caught.then_some(()).ok_or(hint)
    }
}

// The Inpulse detent is 64. Each half has a different number of steps.
fn bipolar(raw: u8) -> f32 {
    (f32::from(raw) - 64.) / if raw < 64 { 64. } else { 63. }
}

fn position(value: f32) -> f32 {
    64. + value * if value < 0. { 64. } else { 63. }
}

impl Mixer {
    pub(super) fn reset_deck(&mut self, d: usize) {
        self.channels[d] = Default::default();
    }

    pub(super) fn reset_disabled(&mut self, filters: bool, crossfader_disabled: bool) {
        if !filters {
            for channel in &mut self.channels {
                channel[1] = Pickup::default();
            }
        }
        if crossfader_disabled {
            self.cross = Pickup::default();
        }
    }

    pub(super) fn crossfade(&mut self, e: &mut Engine, raw: u8) -> Result<(), &'static str> {
        if e.mixer.disabled {
            self.cross = Pickup::default();
            return Ok(());
        }
        let target = position(e.crossfade);
        self.cross.apply(
            &mut e.crossfade,
            raw,
            target,
            bipolar(raw),
            "Move the crossfader through its displayed position to pick it up.",
        )
    }

    pub(super) fn channel(
        &mut self,
        e: &mut Engine,
        d: usize,
        cc: u8,
        raw: u8,
    ) -> Result<(), &'static str> {
        let Some(pickup) = self.channels[d].get_mut(usize::from(cc)) else {
            return Ok(());
        };
        let deck = &mut e.decks[d];
        let x = bipolar(raw);
        let (current, target, value, hint) = match cc {
            0 => {
                let target = deck.gain * 127.;
                (
                    &mut deck.gain,
                    target,
                    f32::from(raw) / 127.,
                    "Move the channel fader through its displayed position to pick it up.",
                )
            }
            1 if !e.mixer.filters => {
                *pickup = Pickup::default();
                return Ok(());
            }
            1 => {
                let target = position(deck.filter);
                (
                    &mut deck.filter,
                    target,
                    x,
                    "Move FILTER through its displayed position to pick it up.",
                )
            }
            2..=4 => {
                let band = usize::from(cc - 2);
                let db = &mut deck.eq[band];
                let boost = e.mixer.eq_boost();
                let target = position(*db / if *db < 0. { 24. } else { boost });
                let hints = [
                    "Move LOW through its displayed position to pick it up.",
                    "Move MID through its displayed position to pick it up.",
                    "Move HIGH through its displayed position to pick it up.",
                ];
                (
                    db,
                    target,
                    x * if x < 0. { 24. } else { boost },
                    hints[band],
                )
            }
            5 => {
                // Original trim is linear 0–2. The native trim strip is ±12 dB.
                if deck.trim_db > 20. * 2_f32.log10() {
                    *pickup = Pickup::default();
                    return Err("Lower on-screen Trim to +6 dB or less for MIDI pickup.");
                }
                let value = if raw == 0 {
                    -12.
                } else {
                    (20. * (1. + x).log10()).max(-12.)
                };
                let target = if value == -12. && deck.trim_db == -12. {
                    f32::from(raw)
                } else {
                    position(10_f32.powf(deck.trim_db / 20.) - 1.)
                };
                (
                    &mut deck.trim_db,
                    target,
                    value,
                    "Move TRIM through its displayed position to pick it up.",
                )
            }
            _ => return Ok(()),
        };
        pickup.apply(current, raw, target, value, hint)
    }
}
