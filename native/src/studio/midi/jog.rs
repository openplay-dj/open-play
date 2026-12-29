use super::{Context, Duration, Instant, Midi, Studio, VecDeque};

const WINDOW: Duration = Duration::from_millis(80);
const RELEASE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(super) struct Jog {
    vinyl_off: bool,
    touch: Option<Touch>,
    ticks: VecDeque<(Instant, i32)>,
}

struct Touch {
    fast: bool,
    seconds_per_tick: f64,
    position: f64,
    last: Option<Instant>,
}

impl Jog {
    fn tick(&mut self, at: Instant, delta: i32) -> f64 {
        while self.ticks.len() >= 64
            || self
                .ticks
                .front()
                .is_some_and(|(t, _)| at.duration_since(*t) > WINDOW)
        {
            self.ticks.pop_front();
        }
        self.ticks.push_back((at, delta));
        f64::from(self.ticks.iter().map(|(_, x)| *x).sum::<i32>()) * 0.008
    }
}

impl Midi {
    pub(in crate::studio) fn retire_jog(&mut self, d: usize) {
        self.jogs[d].touch = None;
        self.jogs[d].ticks.clear();
        if let Some(input) = &mut self.input {
            input.retire_touch(d);
        }
    }

    pub(crate) fn vinyl(&self, d: usize) -> bool {
        !self.jogs[d].vinyl_off
    }
}

impl Studio {
    pub(super) fn expire_wheels(&mut self, ctx: &Context) {
        let now = Instant::now();
        for (d, jog) in self.midi.jogs.iter_mut().enumerate() {
            let Some(&(last, _)) = jog.ticks.back() else {
                continue;
            };
            let left = RELEASE.saturating_sub(now.duration_since(last));
            if left.is_zero() {
                jog.ticks.clear();
                self.audio.edit(|e| e.decks[d].set_wheel_bend(0., 0.));
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }

    pub(super) fn drop_wheels(&mut self) {
        self.audio.edit(|e| {
            let mut changed = false;
            for deck in &mut e.decks {
                deck.set_wheel_bend(0., 0.);
                if deck.wheel_held() {
                    deck.end_scratch();
                    changed = true;
                }
            }
            if changed {
                e.transport_changed();
            }
        });
    }

    pub(crate) fn toggle_vinyl(&mut self, d: usize) {
        self.midi.retire_jog(d);
        self.audio.edit(|e| {
            let deck = &mut e.decks[d];
            deck.set_wheel_bend(0., 0.);
            if deck.wheel_held() {
                deck.end_scratch();
                e.transport_changed();
            }
        });
        let on = !self.midi.vinyl(d);
        self.midi.jogs[d].vinyl_off = !on;
        self.message = format!(
            "Deck {} · Vinyl {}",
            (b'A' + d as u8) as char,
            if on { "on" } else { "off" }
        );
    }

    pub(super) fn press_wheel(&mut self, d: usize, fast: bool) -> Result<(), &'static str> {
        let vinyl = self.midi.vinyl(d);
        let result = self.audio.edit(|e| {
            let deck = &mut e.decks[d];
            if deck.playing && !vinyl && !fast {
                return Ok(None);
            }
            deck.set_wheel_bend(0., 0.);
            let position = e.begin_scratch(d)?;
            e.decks[d].move_wheel(position, 0., 0.02);
            Ok::<_, &'static str>(Some(position))
        });
        match result {
            Ok(None) => return Ok(()),
            Err(reason) => {
                self.midi.retire_jog(d);
                return Err(reason);
            }
            Ok(Some(position)) => {
                self.cancel_autoplay(d);
                let rpm = f64::from(self.library.platter_speed as u8);
                let jog = &mut self.midi.jogs[d];
                jog.ticks.clear();
                jog.touch = Some(Touch {
                    fast,
                    position,
                    seconds_per_tick: 60. / rpm / 248. * if fast { 4. } else { 1. },
                    last: None,
                });
            }
        }
        Ok(())
    }

    pub(super) fn release_wheel(&mut self, d: usize, fast: bool) {
        let jog = &mut self.midi.jogs[d];
        if jog.touch.as_ref().is_some_and(|t| t.fast == fast) {
            jog.touch = None;
            self.audio.edit(|e| {
                if e.decks[d].wheel_held() {
                    e.decks[d].end_scratch();
                    e.transport_changed();
                }
            });
        }
    }

    pub(super) fn jog_motion(
        &mut self,
        d: usize,
        surface: bool,
        delta: i32,
        at: Instant,
    ) -> Result<(), &'static str> {
        let jog = &mut self.midi.jogs[d];
        if let Some(touch) = &mut jog.touch {
            if !surface {
                return Ok(());
            }
            let interval = touch
                .last
                .replace(at)
                .map_or(0.02, |t| at.duration_since(t).as_secs_f64().max(0.001));
            let idle = (interval * 2.).clamp(0.020, 0.100);
            let delay = at.elapsed().as_secs_f64();
            let moved = self.audio.edit(|e| {
                let deck = &mut e.decks[d];
                if !deck.wheel_held() {
                    return false;
                }
                let Some(track) = &deck.track else {
                    return false;
                };
                let length = track.samples.len() as f64 / f64::from(track.rate);
                let next =
                    (touch.position + f64::from(delta) * touch.seconds_per_tick).clamp(0., length);
                let velocity = if delay >= idle {
                    0.
                } else {
                    (next - touch.position) / interval
                };
                touch.position = next;
                deck.move_wheel(next, velocity, (idle - delay).max(0.));
                true
            });
            if !moved {
                self.midi.retire_jog(d);
            }
            return Ok(());
        }
        let remaining = RELEASE.saturating_sub(at.elapsed());
        if remaining.is_zero() {
            return Ok(());
        }
        let bend = jog.tick(at, delta);
        let result = self.audio.edit(|e| {
            let deck = &mut e.decks[d];
            if deck.scratching() || deck.auditioning() || deck.pitch_audition() {
                return Err("Release Cue, the pad or scratch before nudging.");
            }
            if deck.playing {
                deck.set_wheel_bend(bend, remaining.as_secs_f64());
                Ok(true)
            } else {
                let t = deck.track.as_ref().ok_or("Load a track first.")?;
                let fraction = (deck.position + f64::from(delta) * 0.01 * f64::from(t.rate))
                    / t.samples.len() as f64;
                e.seek_preview(d, fraction)?;
                Ok(false)
            }
        });
        if result != Ok(true) {
            jog.ticks.clear();
        }
        if result == Ok(false) {
            self.cancel_autoplay(d);
        }
        result.map(|_| ())
    }
}
