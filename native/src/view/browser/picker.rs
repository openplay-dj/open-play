use crate::studio::Studio;
use eframe::egui::Context;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    task::{Context as TaskContext, Poll, Waker},
    time::Duration,
};

enum Selection {
    Files(Vec<PathBuf>),
    Folder(PathBuf),
    Relink(usize, PathBuf, PathBuf),
}

type Dialog = Pin<Box<dyn Future<Output = Option<Selection>> + Send>>;

#[derive(Default)]
pub(crate) struct Picker {
    dialog: Option<Dialog>,
}

impl Picker {
    pub(crate) fn pending(&self) -> bool {
        self.dialog.is_some()
    }
}

fn launch(
    app: &mut Studio,
    ctx: &Context,
    dialog: impl Future<Output = Option<Selection>> + Send + 'static,
) {
    if app.picker.pending() || app.restore_summary().is_some() {
        return;
    }
    app.picker.dialog = Some(Box::pin(dialog));
    ctx.request_repaint();
}

fn music() -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().add_filter(
        "Music",
        &["mp3", "wav", "flac", "m4a", "aiff", "aif", "ogg"],
    )
}

pub(super) fn files(app: &mut Studio, ctx: &Context) {
    launch(app, ctx, async {
        let files = music().pick_files().await?;
        Some(Selection::Files(
            files.into_iter().map(PathBuf::from).collect(),
        ))
    });
}

pub(super) fn folder(app: &mut Studio, ctx: &Context) {
    launch(app, ctx, async {
        let path = rfd::AsyncFileDialog::new().pick_folder().await?;
        Some(Selection::Folder(path.into()))
    });
}

pub(super) fn relink(app: &mut Studio, ctx: &Context, index: usize) {
    let Some(row) = app.library.rows.get(index) else {
        return;
    };
    let original = row.path.clone();
    launch(app, ctx, async move {
        let path = music().pick_file().await?;
        Some(Selection::Relink(index, original, path.into()))
    });
}

pub(super) fn poll(app: &mut Studio, ctx: &Context) {
    let Some(dialog) = &mut app.picker.dialog else {
        return;
    };
    // First poll constructs the native sheet on the running window's UI thread.
    // The timer keeps polling even when all decks are paused.
    let result = dialog
        .as_mut()
        .poll(&mut TaskContext::from_waker(Waker::noop()));
    let Poll::Ready(selection) = result else {
        ctx.request_repaint_after(Duration::from_millis(32));
        return;
    };
    app.picker.dialog = None;
    ctx.request_repaint();
    match selection {
        None => {}
        Some(Selection::Files(files)) => app.import(files, false),
        Some(Selection::Folder(folder)) => app.import_folder(folder),
        Some(Selection::Relink(index, original, path)) => {
            if app.library.index(&original) == Some(index) {
                app.relink(index, path);
            } else {
                app.message = "This track moved while choosing a file. Select it again.".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{checks::recovery, engine::Deck, view};
    use eframe::egui::{RawInput, Rect, Shape, pos2, vec2};
    use std::{fs, future, sync::mpsc};

    #[test]
    fn four_deck_pending_picker_keeps_painting_and_imports_once() {
        let dir = std::env::temp_dir().join(format!("openplay-picker-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let first = dir.join("first.wav");
        let next = dir.join("next.wav");
        for path in [&first, &next] {
            fs::write(path, recovery::fixture_wav()).unwrap();
        }
        let mut app = Studio::new(4, None, false).unwrap();
        app.import(vec![first; 4], true);
        recovery::settle(&mut app);
        for d in 0..4 {
            app.act(d, Deck::toggle);
        }
        let epochs = app.deck_epoch;
        let ctx = Context::default();
        view::style(&ctx);
        let paint = |app: &mut Studio| {
            let frame = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1360., 900.))),
                    focused: true,
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            );
            assert!(
                frame
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "+ Import"))
            );
        };
        let (send, receive) = mpsc::channel();
        launch(
            &mut app,
            &ctx,
            future::poll_fn(move |_| receive.try_recv().map_or(Poll::Pending, Poll::Ready)),
        );
        launch(&mut app, &ctx, future::ready(None));
        for _ in 0..3 {
            paint(&mut app);
            assert!(app.picker.pending());
            assert!(app.restore_blocker().unwrap().contains("choosing files"));
            assert_eq!(app.library.rows.len(), 1);
        }
        send.send(Some(Selection::Files(vec![next.clone()])))
            .unwrap();
        paint(&mut app);
        assert!(!app.picker.pending());
        recovery::settle(&mut app);
        launch(&mut app, &ctx, future::ready(None));
        paint(&mut app);
        assert!(!app.picker.pending());
        let stale = Selection::Relink(0, next.clone(), dir.join("moved.wav"));
        launch(&mut app, &ctx, future::ready(Some(stale)));
        paint(&mut app);
        assert!(app.message.contains("track moved"));
        assert!(!app.busy());
        assert_eq!(app.library.index(&next), Some(1));
        assert_eq!(app.library.rows.len(), 2);
        assert!(app.library.rows.iter().all(|row| !row.overview.is_empty()));
        assert_eq!(app.deck_epoch, epochs);
        assert!(!app.audible && app.audio.edit(|e| e.decks.iter().all(|deck| deck.playing)));
        app.stop_all();
        drop(app);
        fs::remove_dir_all(dir).unwrap();
    }
}
