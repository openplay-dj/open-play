#![forbid(unsafe_code)]
mod audio;
#[cfg(test)]
mod checks;
mod engine;
mod grid;
mod key;
mod library;
mod media;
mod recording;
mod studio;
mod view;
mod wave;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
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
