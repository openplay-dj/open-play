use super::{Arc, Studio, Track};

impl Studio {
    // Double and Eject can run while the current paint still owns the old PCM.
    // Only the first displacement per deck can appear in that frame's snapshot.
    pub(super) fn stage_retired(&mut self, deck: usize, old: Option<Arc<Track>>) {
        if let Some(track) = old {
            if self.unloaded[deck].is_none() {
                self.unloaded[deck] = Some(track);
            } else {
                self.retire(track);
            }
        }
    }

    pub(crate) fn drain_retired(&mut self) {
        for track in std::mem::take(&mut self.unloaded).into_iter().flatten() {
            self.retire(track);
        }
    }

    pub(super) fn retire(&self, track: Arc<Track>) {
        // After the paint owners are gone, installed tracks and Doubles still
        // owned by another deck need no worker slot until their last release.
        if Arc::strong_count(&track) == 1 {
            // Never block the UI or grow an unbounded queue on overload.
            let _ = self.retire.try_send(track);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui;
    use crate::studio::{Decoded, Job, mpsc};

    fn track() -> Track {
        Track {
            samples: vec![[0.; 2]; 8000],
            rate: 8000,
            overview: vec![[0.; 3]; 1600],
            grid: None,
            detail: Default::default(),
            tags: Default::default(),
            key: None,
        }
    }

    #[test]
    fn retirement_after_four_deck_draw() {
        let mut app = Studio::new(4, None, false).unwrap();
        // Stand in for the worker so the handoff is observable without a sleep.
        let (sender, retired) = mpsc::sync_channel(4);
        app.retire = sender;
        for d in 0..4 {
            let i = app.library.add(format!("deck-{d}.wav").into());
            let t = track();
            app.library.set_preview(i, &t.overview, 1.);
            app.loaded[d] = Some(app.library.rows[i].path.clone());
            app.audio.edit(|e| e.decks[d].load(Arc::new(t)));
        }
        let original = app.audio.edit(|e| {
            e.decks
                .each_ref()
                .map(|d| Arc::downgrade(d.track.as_ref().unwrap()))
        });
        let index = app.library.add("replacement.wav".into());
        app.request(index, 3);
        let (tx, result) = mpsc::channel();
        tx.send(Ok(Decoded {
            track: track(),
            digest: [1; 32],
            level: None,
            key_issue: None,
            from_alternate: false,
        }))
        .unwrap();
        app.job = Some(Job {
            index,
            path: app.library.rows[index].path.clone(),
            result,
            background: None,
            relink_revision: None,
            selection: None,
        });
        let ctx = egui::Context::default();
        crate::view::style(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1360., 900.),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw(ctx));
        assert_eq!(app.timing_row(3), Some(index));
        // Only a sole owner can reach the queue. A deferred tick before
        // dropping the frame would leave the last release to the painter.
        let old = retired.try_recv().expect("old D must reach cleanup");
        assert_eq!(Arc::as_ptr(&old), original[3].as_ptr());
        assert!(retired.try_recv().is_err());

        // Hold the same frames a paint would own during Double and two ejects.
        let paint = app
            .audio
            .edit(|e| e.decks.each_ref().map(|d| d.track.clone()));
        app.double(1);
        assert_eq!(app.loaded[1], app.loaded[0]);
        app.unload(0);
        app.unload(2);
        assert!(retired.try_recv().is_err());
        drop(paint);
        app.drain_retired();
        let sent: Vec<_> = retired.try_iter().collect();
        assert_eq!(sent.len(), 2);
        for d in [1, 2] {
            assert!(sent.iter().any(|t| Arc::as_ptr(t) == original[d].as_ptr()));
        }
        assert_eq!(original[0].strong_count(), 1);
        app.unload(1);
        app.tick();
        assert_eq!(
            Arc::as_ptr(&retired.try_recv().unwrap()),
            original[0].as_ptr()
        );
    }
}
