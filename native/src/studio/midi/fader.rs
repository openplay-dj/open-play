use crate::engine::Engine;

#[derive(Default, Clone, Copy)]
pub(super) struct Fader {
    position: Option<f64>,
    caught_at: Option<f64>,
    pub relative: bool,
    absolute_next: bool,
}

impl Fader {
    pub fn physical(&self, range: f64) -> Option<f64> {
        self.position.map(|p| 1. + p * range)
    }

    pub fn restore(
        &mut self,
        engine: &mut Engine,
        deck: usize,
        range: f64,
    ) -> Result<(), &'static str> {
        if let Some(rate) = self.physical(range) {
            engine.set_rate(deck, rate)?;
            self.caught_at = Some(rate);
        } else {
            self.absolute_next = true;
        }
        self.relative = false;
        Ok(())
    }

    pub fn motion(
        &mut self,
        engine: &mut Engine,
        deck: usize,
        range: f64,
        position: f64,
        ignore: bool,
    ) -> Result<(), &'static str> {
        let d = &engine.decks[deck];
        let rate = d.rate;
        let linked = d.synced || engine.master_deck == Some(deck);
        let previous = self.physical(range);
        let physical = 1. + position * range;
        self.position = Some(position);
        if ignore {
            self.caught_at = None;
            return Ok(());
        }
        if linked || self.relative {
            // Relative travel says nothing about absolute pickup after a
            // master change, even if this packet reports zero movement.
            self.caught_at = None;
            self.absolute_next = false;
            // Keep the hardware range even if Sync extended the on-screen scale.
            // Apply travel to the current rate so a mouse move reanchors the fader.
            let delta = physical - previous.unwrap_or(physical);
            if delta.abs() < 1e-12 {
                return Ok(());
            }
            return engine.set_rate(deck, rate + delta);
        }
        let tolerance = range / 63.;
        let crossed = previous.is_some_and(|p| (p - rate) * (physical - rate) <= 0.);
        let caught = self
            .caught_at
            .is_some_and(|old| (old - rate).abs() <= tolerance);
        if !self.absolute_next && !caught && !crossed && (physical - rate).abs() > tolerance {
            self.caught_at = None;
            return Err("Move the fader through the displayed tempo to pick it up.");
        }
        engine.set_rate(deck, physical)?;
        self.absolute_next = false;
        self.caught_at = Some(engine.decks[deck].rate);
        Ok(())
    }
}
