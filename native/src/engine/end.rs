use super::Deck;

impl Deck {
    // A paused playhead at the last frame could also be a manual seek or a
    // session restore. Only the renderer can report a real crossing.
    pub(super) fn finish_boundary(&mut self, start: f64, len: f64, linked_without_loop: bool) {
        if self.audition {
            self.cue_up();
            return;
        }
        if self.repeat && linked_without_loop {
            self.sync_loss = Some("Too short to repeat in Sync.");
        }
        let ended = !self.reverse
            && !self.repeat
            && self.region.is_none()
            && (!self.rolling() || self.slicing())
            && !self.scratching()
            && !self.overlay.active()
            && (0.0..len).contains(&start)
            && self.position.is_finite()
            && self.position >= len;
        self.position = if self.reverse { 0. } else { len };
        self.pause();
        self.natural_end = ended;
    }

    pub(crate) fn has_natural_end(&self) -> bool {
        self.natural_end
    }

    pub fn take_natural_end(&mut self) -> bool {
        std::mem::take(&mut self.natural_end) && !self.repeat
    }
}

#[cfg(test)]
#[test]
fn natural_end_only_after_forward_playback() {
    use super::{Engine, tests::track};
    let mut engine = Engine::default();
    let song = track(8000, 120., |_| [0.25; 2]);
    for deck in &mut engine.decks {
        deck.load(song.clone());
        deck.position = deck.frames() - 0.5;
    }
    let [a, b, c, d] = &mut engine.decks;
    a.toggle();
    b.cue = b.position;
    b.cue_down();
    c.repeat = true;
    c.toggle();
    d.slip = true;
    d.toggle();
    engine.begin_scratch(3).unwrap();
    let mut out = [[0.; 2]; 8];
    engine.render(&mut out, 8000);
    engine.render(&mut out, 8000);
    let [a, b, c, d] = &mut engine.decks;
    assert!(a.take_natural_end());
    assert!(!a.take_natural_end());
    assert!(!b.playing && !b.take_natural_end());
    assert!(c.playing && !c.take_natural_end());
    assert!(!d.playing && !d.take_natural_end());

    for deck in &mut engine.decks {
        deck.load(song.clone());
        deck.position = deck.frames() - 1.;
        deck.toggle();
    }
    engine.render(&mut out, 8000);
    let [a, b, c, d] = &mut engine.decks;
    a.pause();
    b.seek(1.);
    c.load(song);
    d.toggle();
    assert!(engine.decks.iter_mut().all(|deck| !deck.take_natural_end()));
}
