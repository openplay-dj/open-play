#![forbid(unsafe_code)]
mod audio;
#[cfg(test)]
mod checks;
#[cfg(all(feature = "window-trace", not(test)))]
mod checks {
    pub(crate) mod cost;
}
mod engine;
mod grid;
mod key;
mod library;
mod loudness;
mod media;
mod profile;
mod recording;
mod studio;
mod view;
mod wave;
#[cfg(feature = "window-trace")]
mod window_trace;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    #[cfg(feature = "window-trace")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--trace-replacement")
    {
        return window_trace::run();
    }
    let mut audible = false;
    let mut cue_output = false;
    let mut decks = 2;
    let mut library = std::env::var_os("HOME").map(|home| {
        PathBuf::from(home).join("Library/Application Support/Open Play Rust/library.json")
    });
    let mut paths = vec![];
    let mut positional = false;
    for arg in std::env::args_os().skip(1) {
        if !positional && arg == "--" {
            positional = true;
        } else if !positional && arg == "--audio" {
            audible = true;
        } else if !positional && arg == "--cue-output" {
            cue_output = true;
        } else if !positional && arg == "--four" {
            decks = 4;
        } else if !positional && arg == "--temporary" {
            library = None;
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    if paths.len() > 2 {
        decks = 4;
    }
    let _profile = profile::claim(library.as_deref())
        .map_err(|error| eframe::Error::AppCreation(error.into()))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360., 900.])
            .with_min_inner_size([970., 700.]),
        ..Default::default()
    };
    eframe::run_native(
        "Open Play · Rust Preview",
        options,
        Box::new(move |cc| {
            view::style(&cc.egui_ctx);
            let mut app = studio::Studio::with_cue(decks, library, audible, cue_output)?;
            app.import(paths, true);
            Ok(Box::new(app))
        }),
    )
}
