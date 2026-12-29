use super::*;
use crate::library::Row;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Default)]
struct Report {
    titles: Vec<usize>,
    audio: Vec<usize>,
    group: HashMap<[u8; 32], usize>,
    unknown: usize,
}

fn collect(rows: &[Arc<Row>]) -> Report {
    let mut titles = HashMap::<String, Vec<usize>>::new();
    let mut audio = HashMap::<[u8; 32], Vec<usize>>::new();
    let mut report = Report::default();
    for (i, row) in rows.iter().enumerate() {
        let name = table::track_name(row).trim().to_lowercase();
        if !name.is_empty() {
            titles.entry(name).or_default().push(i);
        }
        if let Some(key) = row.pcm_sha256 {
            audio.entry(key).or_default().push(i);
        } else {
            report.unknown += 1;
        }
    }

    let mut repeated: Vec<_> = titles
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .collect();
    repeated.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    for (_, ids) in repeated {
        report.titles.extend(ids);
    }
    let mut copies: Vec<_> = audio.into_iter().filter(|(_, ids)| ids.len() > 1).collect();
    copies.sort_unstable_by_key(|(_, ids)| ids[0]);
    for (i, (key, ids)) in copies.into_iter().enumerate() {
        report.group.insert(key, i + 1);
        report.audio.extend(ids);
    }
    report
}

#[derive(Clone)]
struct Review {
    generation: u64,
    count: usize,
    result: Arc<OnceLock<Result<Report, String>>>,
    by_audio: bool,
}

fn start(ui: &Ui, app: &Studio, id: Id) {
    let result = Arc::new(OnceLock::new());
    let worker = result.clone();
    let rows = app.library.rows.clone();
    let ctx = ui.ctx().clone();
    if let Err(e) = std::thread::Builder::new()
        .name("open-play-duplicate-review".into())
        .spawn(move || {
            let _ = worker.set(Ok(collect(&rows)));
            ctx.request_repaint();
        })
    {
        let _ = result.set(Err(e.to_string()));
    }
    let state = Review {
        generation: app.generation,
        count: app.library.rows.len(),
        result,
        by_audio: false,
    };
    ui.data_mut(|d| d.insert_temp(id.with("duplicates"), state));
    ui.ctx().request_repaint();
}

pub(super) fn clear(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.remove::<Review>(id.with("duplicates")));
}

pub(super) fn button(ui: &mut Ui, app: &Studio, id: Id) {
    if ui
        .add_enabled(
            !app.library.rows.is_empty(),
            Button::new("Find duplicate names"),
        )
        .on_hover_text("Compare titles and saved audio fingerprints, even for renamed tracks.")
        .clicked()
    {
        start(ui, app, id);
    }
}

pub(super) fn review(ui: &mut Ui, app: &Studio, id: Id) -> bool {
    let key = id.with("duplicates");
    let Some(mut state) = ui.data(|d| d.get_temp::<Review>(key)) else {
        return false;
    };
    if ui.button("Back to files and playlists").clicked() {
        clear(ui, id);
        return false;
    }
    ui.heading("Duplicate review");
    ui.label("Read-only comparison of saved library data. Files on disk are not checked.");
    let Some(result) = state.result.get() else {
        ui.spinner();
        ui.label("Comparing library entries…");
        return true;
    };
    // Report indices are valid only for the generation captured at button press.
    if state.generation != app.generation || state.count != app.library.rows.len() {
        ui.label("Library changed. Refresh to see current results.");
        if ui.button("Refresh results").clicked() {
            start(ui, app, id);
        }
        return true;
    }
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            ui.label(format!("Could not compare tracks. {e}"));
            return true;
        }
    };
    let previous = state.by_audio;
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut state.by_audio,
            false,
            format!("Same title ({})", report.titles.len()),
        );
        ui.selectable_value(
            &mut state.by_audio,
            true,
            format!("Same audio ({})", report.audio.len()),
        );
    });
    ui.label("Matching audio numbers indicate identical saved fingerprints. A unique fingerprint has no match in this library.");
    if report.unknown > 0 {
        ui.weak(format!(
            "{} tracks have no saved fingerprint.",
            report.unknown
        ));
    }
    let ids = if state.by_audio {
        &report.audio
    } else {
        &report.titles
    };
    if ids.is_empty() {
        ui.label(if state.by_audio {
            "No matching saved fingerprints."
        } else {
            "No duplicate names."
        });
    } else {
        let height = 2. * ui.text_style_height(&TextStyle::Body) + ui.spacing().item_spacing.y;
        ScrollArea::vertical()
            .id_salt(state.by_audio)
            .max_height(280.)
            .show_rows(ui, height, ids.len(), |ui, range| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                for &i in &ids[range] {
                    let row = &app.library.rows[i];
                    let identity = match row.pcm_sha256 {
                        None => "Unknown audio".to_owned(),
                        Some(key) => match report.group.get(&key) {
                            Some(n) => format!("Audio {n}"),
                            None => "Unique fingerprint".to_owned(),
                        },
                    };
                    ui.label(format!("{identity} · {}", table::track_name(row)));
                    let path = row.path.to_string_lossy();
                    ui.weak(&*path).on_hover_text(&*path);
                }
            });
    }
    if state.by_audio != previous {
        ui.data_mut(|d| d.insert_temp(key, state));
    }
    true
}

#[test]
fn duplicate_review_groups_saved_audio_separately_from_titles() {
    let mut lib = crate::library::Library::open(None).unwrap();
    for (file, title, fingerprint) in [
        ("Intro.wav", "", Some([1; 32])),
        ("renamed.mp3", "INTRO", Some([2; 32])),
        ("offline.flac", "Intro", None),
        ("copy.wav", "Set opener", Some([1; 32])),
        ("other.mp3", "Other", None),
    ] {
        let id = lib.add(file.into());
        let row = lib.edit_row(id);
        row.tags.title = title.into();
        row.pcm_sha256 = fingerprint;
    }
    let report = collect(&lib.rows);
    assert_eq!(report.titles, [0, 1, 2]);
    assert_eq!(report.audio, [0, 3]);
    assert_eq!(report.group.get(&[1; 32]), Some(&1));
    assert!(!report.group.contains_key(&[2; 32]));
    assert_eq!(report.unknown, 2);
}
