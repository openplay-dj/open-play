use super::*;

#[derive(Default)]
pub(super) struct Drops {
    serial: u64,
    claims: [Option<u64>; 4],
    offer: Option<(usize, PathBuf)>,
}

#[derive(Clone, Copy)]
pub(super) struct Claim {
    deck: Option<usize>,
    serial: u64,
}

impl Studio {
    // Capture intent before scanning. A directory can have an audio extension,
    // so only the worker's single loose file can exercise this claim.
    pub fn drop_files(&mut self, paths: Vec<PathBuf>, deck: Option<usize>, single: bool) {
        let eligible = deck.is_none_or(|d| self.accepts_file_drop(d));
        let drops = &mut self.folders.drops;
        drops.serial = drops.serial.wrapping_add(1);
        drops.offer = None;
        let claim = (eligible && single && paths.len() == 1 && scan::supported(&paths[0]))
            .then_some(Claim {
                deck,
                serial: drops.serial,
            });
        if let Some(d) = deck.filter(|&d| d < self.count) {
            drops.claims[d] = claim.map(|c| c.serial);
            if claim.is_none() {
                self.message = "Library import only. Drop one song on an idle deck to load.".into();
            }
        }
        if claim.is_some() {
            self.message.clear();
        }
        self.enqueue_drop(paths, Destination::NewCrates, claim);
    }

    pub(in crate::studio) fn cancel_drop(&mut self, d: usize) {
        self.folders.drops.claims[d] = None;
    }

    pub(in crate::studio) fn reset_drops(&mut self) {
        let drops = &mut self.folders.drops;
        drops.claims.fill(None);
        drops.offer = None;
        drops.serial = drops.serial.wrapping_add(1);
    }

    fn accepts_file_drop(&self, d: usize) -> bool {
        d < self.count
            && self
                .audio
                .edit(|e| self.file_drop_available(d, &e.decks[d]))
    }

    pub fn file_drop_available(&self, d: usize, deck: &Deck) -> bool {
        d < self.count
            && !self.held[d]
            && self.pending[d].is_none()
            && self.autoplay_pending(d).is_none()
            && self.restore_summary().is_none()
            && !deck.playing
            && !deck.scratching()
            && !deck.auditioning()
            && !deck.pitch_audition()
            && !deck.rolling()
            && !deck.censoring()
    }

    pub fn dropped_track(&self) -> Option<usize> {
        let (row, path) = self.folders.drops.offer.as_ref()?;
        (self.library.rows.get(*row)?.path == *path).then_some(*row)
    }

    pub fn choose_dropped_track(&mut self, deck: Option<usize>) {
        if let (Some(row), Some(d)) = (self.dropped_track(), deck) {
            if !self.accepts_file_drop(d) {
                return;
            }
            self.request(row, d);
        }
        self.folders.drops.offer = None;
    }
}

impl Batch {
    pub(in crate::studio) fn apply_file_drop(&self, app: &mut Studio, row: usize) {
        let Some(Claim { deck, serial }) = self.claim else {
            return;
        };
        let drops = &mut app.folders.drops;
        if let Some(d) = deck {
            if drops.claims[d] == Some(serial) && app.accepts_file_drop(d) {
                // Instant Doubles belongs to library actions, never to an import.
                app.request(row, d);
            }
        } else if serial == drops.serial {
            drops.offer = Some((row, app.library.rows[row].path.clone()));
        }
    }
}
