use super::*;

impl Studio {
    pub(super) fn begin(
        &mut self,
        index: usize,
        path: PathBuf,
        relink: bool,
        selection: Option<analysis::Request>,
    ) {
        let (tx, result) = mpsc::sync_channel(1);
        let input = path.clone();
        let phase = self.library.rows[index].phase;
        let background = (!relink && !self.deck_requested(index)).then_some(self.preparation_epoch);
        let selection = selection.or_else(|| {
            background.and_then(|_| {
                self.library
                    .import_analysis
                    .request(&self.library.rows[index])
            })
        });
        let measure_level = selection
            .as_ref()
            .map_or_else(|| self.library.rows[index].level.is_none(), |r| r.level);
        let fields = selection
            .as_ref()
            .map(|r| (r.tempo, r.key, r.window_seconds));
        let alternate = self
            .library
            .alternate_path(index)
            .filter(|_| !relink)
            .map(Path::to_owned);
        let owners = relink.then(|| self.library.rows.clone());
        std::thread::spawn(move || {
            if let Some(rows) = owners
                && let Err(error) = super::relink::validate(index, &input, &rows)
            {
                let _ = tx.send(Err(error));
                return;
            }
            // A present but changed original must still fail its own identity check.
            let fallback = alternate.filter(|_| relocate::missing(&input));
            let input = fallback.as_deref().unwrap_or(&input);
            // Fingerprint on the decoder thread, before any row or deck can change.
            // Native targets use little-endian stereo f32. Ignore file tags and paths.
            let audio = match fields {
                Some((tempo, key, window)) => {
                    media::decode_window(input, crate::grid::Phase::BassAttack, tempo, key, window)
                }
                None => media::decode_with(input, phase).map(|track| (track, None)),
            };
            let _ = tx.send(audio.map(|(track, key_issue)| {
                let digest = media::sample_digest(track.rate, &track.samples);
                Decoded {
                    from_alternate: fallback.is_some(),
                    level: measure_level
                        .then(|| crate::loudness::measure(&track.samples, track.rate))
                        .flatten(),
                    key_issue,
                    track,
                    digest,
                }
            }));
        });
        self.job = Some(Job {
            index,
            path,
            relink_revision: relink.then_some(self.library.path_revision),
            selection,
            background,
            result,
        });
    }
}
