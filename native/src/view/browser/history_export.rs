use super::{Studio, Ui, table};
use crate::library::{Library, Play, Row};
use eframe::egui::{Button, Id};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
enum Export {
    Writing,
    Finished(String),
}

fn export_id() -> Id {
    Id::new("history csv export")
}

pub(super) fn poll(ui: &Ui, app: &mut Studio) {
    if let Some(Export::Finished(message)) = ui.data(|d| d.get_temp(export_id())) {
        ui.data_mut(|d| d.remove::<Export>(export_id()));
        app.message = message;
    }
}

pub(super) fn selected(library: &Library, session: Option<usize>) -> &[Play] {
    match session {
        None => library.history(),
        Some(index) => library
            .sessions()
            .get(index)
            .map_or(&[], |session| session.entries.as_slice()),
    }
}

pub(super) fn button(ui: &mut Ui, app: &mut Studio, session: Option<usize>) {
    let entries = selected(&app.library, session);
    let busy = ui.data(|d| d.get_temp::<Export>(export_id()).is_some());
    let label = if busy {
        "Exporting History…"
    } else {
        "Export History CSV…"
    };
    if !ui
        .add_enabled(!entries.is_empty() && !busy, Button::new(label))
        .on_hover_text("Save this session in play order, without file paths or audio.")
        .on_disabled_hover_text(if busy {
            "Saving the previous export."
        } else {
            "History is empty."
        })
        .clicked()
    {
        return;
    }
    ui.close();
    let Some(path) = rfd::FileDialog::new()
        .set_title("Save History to a new CSV file")
        .add_filter("CSV", &["csv"])
        .set_file_name("open-play-history.csv")
        .save_file()
    else {
        return;
    };
    let snapshot = match snapshot(&app.library, entries, &path) {
        Ok(rows) => rows,
        Err(message) => {
            app.message = message;
            return;
        }
    };
    let ctx = ui.ctx().clone();
    ui.data_mut(|d| d.insert_temp(export_id(), Export::Writing));
    app.message = "Saving History…".into();
    let worker = std::thread::Builder::new()
        .name("history-export".into())
        .spawn(move || {
            let message = match export(&snapshot, &path) {
                Ok(()) => format!("Saved History to {}", path.display()),
                Err(message) => message,
            };
            ctx.data_mut(|d| d.insert_temp(export_id(), Export::Finished(message)));
            ctx.request_repaint();
        });
    if let Err(error) = worker {
        ui.data_mut(|d| d.remove::<Export>(export_id()));
        app.message = format!("Could not start History export: {error}");
    }
}

type Entry = (Play, Arc<Row>);

fn snapshot(library: &Library, entries: &[Play], path: &Path) -> Result<Vec<Entry>, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        || library.index(path).is_some()
    {
        return Err("Choose a new .csv file outside your music sources.".into());
    }
    entries
        .iter()
        .map(|play| {
            let row = library
                .rows
                .get(play.row)
                .ok_or("Missing track in History.")?;
            Ok((play.clone(), Arc::clone(row)))
        })
        .collect()
}

fn export(entries: &[Entry], path: &Path) -> Result<(), String> {
    let file = File::create_new(path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => "File already exists. Choose a new name.".to_owned(),
        _ => format!("Cannot create History CSV: {error}"),
    })?;
    let mut out = BufWriter::new(file);
    write_history(entries, &mut out)
        .and_then(|()| out.flush())
        .and_then(|()| out.get_ref().sync_all())
        .map_err(|error| format!("History CSV may be incomplete: {error}"))
}

fn write_history(entries: &[Entry], out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"title,deck,time,artist,manual\r\n")?;
    for (play, row) in entries {
        write!(
            out,
            "{},{},{},{},{}\r\n",
            cell(&table::track_name(row)),
            play.deck + 1,
            timestamp(play.at_ms),
            cell(row.tags.artist()),
            play.manual,
        )?;
    }
    Ok(())
}

// Quoting by itself does not stop spreadsheets evaluating track tags as formulas.
fn cell(value: &str) -> String {
    let content =
        value.trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}');
    let formula = content.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
        || value.starts_with(['\t', '\r', '\n']);
    let prefix = if formula { "'" } else { "" };
    format!("\"{prefix}{}\"", value.replace('"', "\"\""))
}

fn instant(ms: u64) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::from_timestamp_millis(ms.try_into().ok()?)
}

fn timestamp(ms: u64) -> String {
    instant(ms).map_or_else(String::new, |dt| {
        dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    })
}

pub(super) fn local_time(ms: u64) -> String {
    instant(ms).map_or_else(
        || "Unknown time".into(),
        |dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

#[test]
fn history_csv_preserves_order_and_guards_files_and_cells() -> Result<(), String> {
    use std::fs;
    let root = std::env::temp_dir().join(format!("openplay-history-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("set.csv");
    let mut library = Library::open(None)?;
    let first = library.add(root.join("private.wav"));
    library.edit_row(first).tags.title = " =\"Été, 雪\"".into();
    library.edit_row(first).tags.artist = "\t@artist".into();
    let next = library.add(root.join("Nueva canción.mp3"));
    assert!(library.record_play(first, 3, true));
    assert!(library.record_play(next, 0, false));
    assert_eq!(timestamp(951_782_400_123), "2000-02-29T00:00:00.123Z");
    assert!(library.archive_history());
    assert!(library.record_play(first, 1, false));
    assert_eq!(selected(&library, None).len(), 1);
    let entries = snapshot(&library, selected(&library, Some(0)), &path)?;
    assert!(selected(&library, Some(99)).is_empty());
    assert!(snapshot(&library, library.history(), &root.join("other.wav")).is_err());
    export(&entries, &path)?;
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(
        saved,
        format!(
            "title,deck,time,artist,manual\r\n\"' =\"\"Été, 雪\"\"\",4,{},\"'\t@artist\",true\r\n\"Nueva canción\",1,{},\"\",false\r\n",
            timestamp(entries[0].0.at_ms),
            timestamp(entries[1].0.at_ms)
        )
    );
    assert!(export(&entries[1..], &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    #[cfg(unix)]
    {
        let link = root.join("link.csv");
        let target = root.join("missing.wav");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(export(&entries, &link).is_err());
        assert!(!target.exists());
    }
    fs::remove_dir_all(root).unwrap();
    Ok(())
}
