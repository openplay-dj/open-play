use super::{Engine, Fade, sync::bounded_rate};

impl Engine {
    pub(super) fn rate_at_seek(&self, d: usize, target: f64) -> Result<f64, &'static str> {
        let deck = &self.decks[d];
        let mut rate = deck.rate;
        if deck.playing
            && self.master_deck == Some(d)
            && self.decks.iter().any(|other| other.synced)
            && let Some(grid) = &deck.grid
        {
            let bpm = grid.local_bpm(deck.position) * deck.rate;
            rate = bounded_rate(bpm / grid.local_bpm(target))
                .ok_or("Release Sync before seeking outside the tempo range.")?;
        }
        Ok(rate)
    }

    // A needle move chooses a new phase, not a new tempo or beat grid.
    // Paused followers keep their armed launch. Live decks keep the offset.
    pub fn seek_preview(&mut self, d: usize, fraction: f64) -> Result<(), &'static str> {
        let deck = &self.decks[d];
        if !fraction.is_finite() || deck.track.is_none() {
            return Err("Choose a position on a loaded track.");
        }
        if deck.audition || deck.scratching() {
            return Err("Release the pad, Cue or scratch before seeking.");
        }
        let rate = self.rate_at_seek(d, fraction.clamp(0., 1.) * deck.frames())?;
        let fade = deck.playing.then(|| {
            // A second drag event may land mid-blend or over a Slip or Roll
            // voice. Continue from the sound actually sent into the mixer.
            if deck.fade.is_some() || deck.overlay.active() || deck.rolling() {
                Fade::seam(deck.mixer.last_input)
            } else {
                Fade::leaving(deck)
            }
        });
        let deck = &mut self.decks[d];
        deck.seek(fraction);
        if deck.playing {
            deck.rate = rate;
            deck.fade = fade;
        }
        self.transport_changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::track;
    use std::sync::Arc;

    fn group() -> Engine {
        let mut e = Engine {
            master: 1.,
            ..Default::default()
        };
        for d in &mut e.decks {
            d.load(track(8000, 120., |_| [0.; 2]));
            d.position = 4000.;
            d.toggle();
        }
        for i in 1..4 {
            e.sync(i).unwrap();
        }
        e
    }

    #[test]
    fn preview_seek_respects_the_manual_offset_until_next_launch() {
        let mut e = group();
        e.seek_preview(3, 0.375).unwrap();
        assert_eq!(
            e.decks.each_ref().map(|d| d.position),
            [4000., 4000., 4000., 9000.]
        );
        e.render(&mut [[0.; 2]; 127], 8000);
        assert!((e.decks[3].position - 9127.).abs() < 1e-6);
        e.decks[3].pause();
        e.seek_preview(3, 0.375).unwrap();
        assert_eq!(e.decks[3].position, 9000.);
        e.decks[3].toggle();
        e.transport_changed();
        assert!((e.decks[3].position - 8127.).abs() < 1e-6);
    }

    #[test]
    fn preview_seek_across_master_marker_keeps_the_mix_at_120() {
        let mut e = group();
        let grid = e.decks[0]
            .grid
            .as_ref()
            .unwrap()
            .warped([(16000., 150.)])
            .unwrap();
        e.decks[0].grid = Some(Arc::new(grid));
        e.seek_preview(0, 0.75).unwrap();
        assert_eq!(
            e.decks.each_ref().map(|d| d.position),
            [18000., 4000., 4000., 4000.]
        );
        assert_eq!(e.decks.each_ref().map(|d| d.rate), [0.8, 1., 1., 1.]);
        e.seek_preview(0, 0.375).unwrap();
        assert!(
            e.decks[1..]
                .iter()
                .all(|d| d.synced && d.position == 4000. && d.rate == 1.)
        );
        assert_eq!(e.master_deck, Some(0));
    }

    #[test]
    fn preview_seek_smooths_repeated_jumps_on_both_channels() {
        let mut e = Engine {
            master: 1.,
            ..Default::default()
        };
        let d = &mut e.decks[0];
        d.load(track(48000, 120., |i| {
            if i < 72000 { [0.7, -0.5] } else { [-0.7, 0.5] }
        }));
        d.gain = 1.;
        d.toggle();
        let mut frames = vec![[0.; 2]; 400];
        e.render(&mut frames[..64], 48000);
        e.seek_preview(0, 0.8).unwrap();
        e.render(&mut frames[64..144], 48000);
        e.seek_preview(0, 0.25).unwrap();
        e.render(&mut frames[144..], 48000);
        let delta = frames
            .windows(2)
            .flat_map(|w| [0, 1].map(|i| (w[1][i] - w[0][i]).abs()))
            .fold(0f32, f32::max);
        println!("Maximum adjacent change {delta:.5}");
        assert!(delta < 0.035);
        assert!(frames[143][0] < frames[64][0] - 0.2);
        assert_eq!(frames[399], frames[63]);
    }
}
