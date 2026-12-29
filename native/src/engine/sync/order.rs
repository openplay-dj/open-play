use super::{Deck, Engine, Reference};
use std::sync::atomic::{AtomicU64, Ordering};

impl Deck {
    pub(in crate::engine) fn begin_playback(&mut self) {
        // Only relative order matters. A hot cue on a running deck is a seek.
        static START_SEQUENCE: AtomicU64 = AtomicU64::new(1);
        if !self.playing {
            self.started = START_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            self.playing = true;
        }
    }
}

impl Engine {
    // Resolve the leader before interpreting the button, as in sync-master.js.
    // Excluding the pressed deck first can retime the outgoing song.
    pub(crate) fn sync_pair(
        &self,
        clicked: usize,
        count: usize,
    ) -> Result<(usize, usize), &'static str> {
        let visible = self.decks.get(..count).ok_or("Invalid deck count.")?;
        if clicked >= count {
            return Err("Choose a visible deck.");
        }
        let (leader, _) = self
            .sync_leader(None)
            .filter(|(index, _)| *index < count)
            .ok_or("Play a deck with a beatgrid first.")?;
        let follower = if leader == clicked {
            let pair = leader ^ 1;
            (0..count)
                .filter(|&i| i != leader && visible[i].track.is_some())
                .min_by_key(|&i| (i != pair, i))
                .ok_or("Load another track before using Sync.")?
        } else {
            clicked
        };
        Ok((leader, follower))
    }

    pub(super) fn sync_leader(&self, incoming: Option<usize>) -> Option<(usize, Reference)> {
        self.decks
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != incoming)
            .filter_map(|(i, _)| self.reference(i).map(|clock| (i, clock)))
            .min_by_key(|&(i, _)| (self.master_deck != Some(i), self.decks[i].started))
    }
}

#[test]
fn sync_auto_master_tracks_start_order_until_manual_selection() {
    use crate::engine::tests::track;
    let mut e = Engine::default();
    for (deck, bpm) in e.decks.iter_mut().zip([124., 121., 120., 132.]) {
        deck.load(track(8000, bpm, |_| [0.; 2]));
    }
    e.decks[3].toggle();
    e.decks[0].toggle();
    e.trigger_pad(3, 0.125, None).unwrap();
    e.sync(2).unwrap();
    assert_eq!(e.master_deck, Some(3));
    assert_eq!(e.decks[2].rate, 132. / 120.);
    assert_eq!(e.decks[0].rate, 1.);

    e.unsync(2);
    e.unsync(3);
    e.decks[3].pause();
    e.decks[3].toggle();
    e.sync(2).unwrap();
    assert_eq!(e.master_deck, Some(0));
    assert_eq!(e.decks[2].rate, 124. / 120.);

    e.select_master(3).unwrap();
    e.sync(2).unwrap();
    assert_eq!(e.master_deck, Some(3));
    assert_eq!(e.decks[2].rate, 132. / 120.);
}
