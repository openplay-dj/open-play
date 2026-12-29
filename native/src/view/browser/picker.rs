use crate::studio::Studio;
use eframe::egui::Context;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    task::{Context as TaskContext, Poll, Waker},
    time::Duration,
};

#[cfg(test)]
mod tests;

type Apply = Box<dyn FnOnce(&mut Studio, &Context, PathBuf) + Send>;

enum Selection {
    Files(Vec<PathBuf>),
    One(PathBuf, Apply),
}

type Dialog = Pin<Box<dyn Future<Output = Option<Selection>> + Send>>;

#[derive(Default)]
pub(crate) struct Picker {
    dialog: Option<Dialog>,
    #[cfg(test)]
    choice: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
}

impl Picker {
    #[cfg(test)]
    pub(crate) fn defer(&mut self) -> std::sync::mpsc::Sender<Option<PathBuf>> {
        let (send, receive) = std::sync::mpsc::channel();
        self.choice = Some(receive);
        send
    }

    pub(crate) fn pending(&self) -> bool {
        self.dialog.is_some()
    }
}

fn available(app: &Studio) -> bool {
    !app.picker.pending() && app.restore_summary().is_none() && !app.reading_backup()
}

fn launch(
    app: &mut Studio,
    ctx: &Context,
    dialog: impl Future<Output = Option<Selection>> + Send + 'static,
) {
    if !available(app) {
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
    request(app, ctx, Kind::ImportFolder, |app, _, path| {
        app.import_folder(path)
    });
}

pub(super) fn relink(app: &mut Studio, ctx: &Context, index: usize) {
    let Some(row) = app.library.rows.get(index) else {
        return;
    };
    let original = row.path.clone();
    request(app, ctx, Kind::Relink, move |app, _, path| {
        if app.library.index(&original) == Some(index) {
            app.relink(index, path);
        } else {
            app.message = "This track moved while choosing a file. Select it again.".into();
        }
    });
}

pub(crate) fn recover_recording(app: &mut Studio, ctx: &Context) {
    let dir = match app.audio.recording_folder() {
        Ok(folder) => folder.to_owned(),
        Err(e) => {
            app.message = e;
            return;
        }
    };
    request(app, ctx, Kind::RecoverRecording(dir), |app, _, path| {
        if let Err(e) = app.recover_recording(path) {
            app.message = e;
        }
    });
}

pub(super) enum Kind {
    RecoverRecording(PathBuf),
    ImportFolder,
    Relink,
    ImportPlaylist,
    ExportPlaylist,
    LocateFolder,
    History,
    Backup(String),
    Restore,
}

impl Kind {
    async fn choose(self) -> Option<PathBuf> {
        let dialog = rfd::AsyncFileDialog::new();
        let file = match self {
            Self::ImportFolder | Self::LocateFolder => dialog.pick_folder().await,
            Self::RecoverRecording(folder) => {
                dialog
                    .set_title("Recover an interrupted Open Play recording as a new WAV")
                    .set_directory(folder)
                    .add_filter("Stereo WAV", &["wav"])
                    .pick_file()
                    .await
            }
            Self::Relink => music().pick_file().await,
            Self::ImportPlaylist => {
                dialog
                    .add_filter("Local playlists", &["m3u", "m3u8"])
                    .pick_file()
                    .await
            }
            Self::ExportPlaylist => {
                dialog
                    .set_title("Save a new playlist")
                    .add_filter("Local playlist", &["m3u8"])
                    .set_file_name("Open Play.m3u8")
                    .save_file()
                    .await
            }
            Self::History => {
                dialog
                    .set_title("Save History to a new CSV file")
                    .add_filter("CSV", &["csv"])
                    .set_file_name("open-play-history.csv")
                    .save_file()
                    .await
            }
            Self::Backup(name) => {
                dialog
                    .set_title("Export to a new backup file")
                    .add_filter("Open Play library", &["json"])
                    .set_file_name(name)
                    .save_file()
                    .await
            }
            Self::Restore => {
                dialog
                    .set_title("Review a library backup")
                    .add_filter("Open Play library", &["json"])
                    .pick_file()
                    .await
            }
        };
        file.map(PathBuf::from)
    }
}

pub(super) fn request(
    app: &mut Studio,
    ctx: &Context,
    kind: Kind,
    apply: impl FnOnce(&mut Studio, &Context, PathBuf) + Send + 'static,
) -> bool {
    if !available(app) {
        app.message = "Finish the open file selection or backup first.".into();
        return false;
    }
    #[cfg(test)]
    let choice = app.picker.choice.take();
    launch(app, ctx, async move {
        #[cfg(test)]
        if let Some(rx) = choice {
            let path = std::future::poll_fn(move |_| match rx.try_recv() {
                Ok(path) => Poll::Ready(path),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Poll::Ready(None),
                Err(std::sync::mpsc::TryRecvError::Empty) => Poll::Pending,
            })
            .await?;
            return Some(Selection::One(path, Box::new(apply)));
        }
        let path = kind.choose().await?;
        Some(Selection::One(path, Box::new(apply)))
    });
    true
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
        Some(Selection::One(path, apply)) => apply(app, ctx, path),
    }
}
