use super::{Deck, Studio};
use crate::key::Key;

fn source(deck: &Deck) -> Option<Key> {
    Key::parse(deck.track.as_ref()?.key.as_deref()?)
}

// Match every already-synced peer. Without a group, use the first playing
// recognized deck, falling back to the first recognized paused deck.
fn plan(decks: &[Deck], d: usize) -> Result<i8, &'static str> {
    let own = source(&decks[d]).ok_or("Analyze this track to find its key first.")?;
    let mut keys = [None; 4];
    let mut first = None;
    let mut playing = None;
    let mut grouped = false;
    for (i, peer) in decks.iter().enumerate() {
        if i == d {
            continue;
        }
        if let Some(key) = source(peer) {
            keys[i] = Some(key);
            first.get_or_insert(i);
            if peer.playing {
                playing.get_or_insert(i);
            }
            grouped |= peer.key_sync;
        }
    }
    let preferred = playing
        .or(first)
        .ok_or("Load another track with a recognized key.")?;
    for (i, peer) in decks.iter().enumerate() {
        let Some(key) = keys[i] else { continue };
        let selected = if grouped {
            peer.key_sync
        } else {
            i == preferred
        };
        if !selected {
            keys[i] = None;
            continue;
        }
        let drift = if peer.key_lock {
            0.
        } else {
            12. * peer.rate.log2()
        };
        if !drift.is_finite() || (drift - drift.round()).abs() > 0.04 {
            return Err([
                "Enable Key Lock or reset tempo on deck A. Its pitch is between semitones.",
                "Enable Key Lock or reset tempo on deck B. Its pitch is between semitones.",
                "Enable Key Lock or reset tempo on deck C. Its pitch is between semitones.",
                "Enable Key Lock or reset tempo on deck D. Its pitch is between semitones.",
            ][i]);
        }
        keys[i] = Some(key.transpose(peer.key_shift).transpose(drift.round() as i8));
    }
    let current = decks[d].key_shift;
    (-24i8..=24)
        .filter(|&shift| {
            let candidate = own.transpose(shift);
            keys.iter()
                .flatten()
                .all(|&peer| candidate.compatible(peer))
        })
        .min_by_key(|&shift| (shift.abs_diff(current), shift.abs(), -shift))
        .ok_or("No compatible key for all Key Sync decks.")
}

fn toggle(decks: &mut [Deck], d: usize) -> Result<(), &'static str> {
    if decks[d].key_sync {
        decks[d].key_sync = false;
    } else {
        let shift = plan(decks, d)?;
        decks[d].set_pitch(true, shift)?;
        decks[d].key_sync = true;
    }
    Ok(())
}

impl Studio {
    fn edit_key(&mut self, d: usize, change: impl FnOnce(&mut [Deck]) -> Result<(), &'static str>) {
        if d >= self.count || self.pending[d].is_some() || self.held[d] {
            self.message = "Finish loading or release Cue before adjusting pitch.".into();
            return;
        }
        let result = self.audio.edit(|e| change(&mut e.decks[..self.count]));
        self.message = result.err().unwrap_or_default().into();
    }

    pub fn set_pitch(&mut self, d: usize, lock: bool, shift: i8) {
        self.edit_key(d, |decks| decks[d].set_pitch(lock, shift));
    }

    pub fn sync_key(&mut self, d: usize) {
        self.edit_key(d, |decks| toggle(decks, d));
    }
}

#[cfg(test)]
#[test]
fn harmonic_key_sync_picks_peers_and_preserves_pitch_on_ambiguity() {
    use crate::{engine::Engine, media::Track};
    use std::sync::Arc;
    let mut decks = Engine::default().decks;
    for (deck, key) in decks.iter_mut().zip(["Am", "Am", "C#m", "Dm"]) {
        deck.load(Arc::new(Track {
            key: Some(key.into()),
            rate: 8000,
            samples: vec![[0.; 2]; 8],
            grid: None,
            overview: vec![],
            tags: Default::default(),
            detail: Default::default(),
        }));
    }
    decks[2].toggle();
    assert_eq!(plan(&decks[..2], 0), Ok(0));
    toggle(&mut decks, 0).unwrap();
    assert!(decks[0].key_sync && decks[0].key_lock);
    assert_eq!(decks[0].key_shift, -1);
    toggle(&mut decks, 0).unwrap();
    assert!(!decks[0].key_sync && decks[0].key_lock);
    assert_eq!(decks[0].key_shift, -1);
    decks[2].rate = 1.01;
    assert!(toggle(&mut decks, 0).is_err());
    assert!(!decks[0].key_sync && decks[0].key_shift == -1);
    decks[1].key_sync = true;
    decks[3].key_sync = true;
    assert_eq!(plan(&decks, 0), Ok(0));
    decks[3].key_shift = 1;
    assert!(toggle(&mut decks, 0).is_err());
    assert!(!decks[0].key_sync && decks[0].key_shift == -1);
}
