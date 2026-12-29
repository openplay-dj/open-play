use super::{Deck, Engine};

impl Engine {
    pub(crate) fn output_busy(&self) -> bool {
        self.recording.is_some()
            || self.decks.iter().any(|deck| {
                // A paused deck can still render the platter or a slice's release.
                deck.playing
                    || deck.audition
                    || deck.scratch_only()
                    || deck.rolling()
                    || deck.slice_preview()
                    || deck.overlay.active()
                    || deck.bend != 0.
            })
    }

    pub(crate) fn reset_output(&mut self) {
        // Pause clears the per-deck signal history and pending end notifications
        // without unloading tracks, dropping loops or changing the mixer controls.
        self.decks.iter_mut().for_each(Deck::pause);
        self.monitor = Default::default();
        self.master_output.reset();
        self.master_peak = 0.;
        self.peaks.fill(0.);
    }
}

#[cfg(test)]
mod tests {
    use super::Engine;
    use crate::engine::tests::track;

    #[test]
    fn stereo_to_cue_starts_at_the_current_headphone_level() {
        let mut engine = Engine {
            cue_mix: 0.,
            ..Engine::default()
        };
        let deck = &mut engine.decks[3];
        deck.load(track(8000, 120., |_| [0.25; 2]));
        deck.headphone = true;
        deck.seek(0.25);
        deck.auto_pad(1.).unwrap();
        let region = deck.loop_range();

        // Stereo has no headphone buffer to advance the old monitor ramp.
        let mut main = [[0.; 2]; 128];
        engine.render(&mut main, 8000);
        engine.cue_level = 0.;
        engine.render(&mut main, 8000);
        assert!(!engine.output_busy());
        engine.reset_output();
        let deck = &mut engine.decks[3];
        assert!(deck.headphone && !deck.playing);
        assert_eq!(deck.position, 6000.);
        assert_eq!(deck.loop_range(), region);

        deck.toggle();
        let mut phones = [[0.; 2]; 128];
        engine.render_with_cue(&mut main, &mut phones, 16000);
        assert!(main[0][0] > 0.);
        assert!(phones.iter().all(|frame| *frame == [0.; 2]));
        engine.cue_level = 0.1;
        engine.render_with_cue(&mut main, &mut phones, 16000);
        assert!(phones[127][0] > 0.);
    }

    #[test]
    fn paused_previews_block_output_change_but_a_paused_sync_group_does_not() {
        let mut engine = Engine::default();
        let audio = track(8000, 120., |_| [0.1; 2]);
        for deck in &mut engine.decks {
            deck.load(audio.clone());
        }
        engine.begin_scratch(2).unwrap();
        assert!(engine.output_busy());
        engine.decks[2].end_scratch();
        assert!(engine.output_busy());
        engine.render(&mut [[0.; 2]; 64], 8000);
        assert!(!engine.output_busy());
        engine.decks[1].begin_roll(1.).unwrap();
        assert!(engine.output_busy());
        engine.decks[1].end_roll();
        engine.decks[0].toggle();
        engine.sync(3).unwrap();
        assert!(engine.output_busy());
        engine.decks[0].pause();
        engine.transport_changed();
        assert!(!engine.output_busy());
        engine.reset_output();
        for d in [0, 3] {
            let deck = &engine.decks[d];
            assert!(deck.synced && !deck.playing);
        }
    }
}
