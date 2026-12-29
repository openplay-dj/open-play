use super::*;
use navigation::Entry;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum List {
    Prepare,
    History(Option<usize>),
}

impl List {
    pub(super) fn empty(self) -> &'static str {
        match self {
            Self::Prepare => "Right-click a track title and choose Add to Prepare.",
            Self::History(_) => "Start a deck or insert a track from its title menu.",
        }
    }
}

pub(super) enum Edit {
    Queue(usize),
    ClaimRemoval(usize),
    Unqueue(usize),
    Insert(usize, usize),
    Remove(usize),
}

impl Edit {
    pub(super) fn apply(self, app: &mut Studio, ui: &Ui) {
        let changed = match self {
            Self::Queue(i) => app.library.add_to_prepare(i),
            Self::ClaimRemoval(i) => return app.cancel_prepared_advance(Some(i)),
            Self::Unqueue(i) => {
                app.cancel_prepared_advance(Some(i));
                app.library.remove_from_prepare(i)
            }
            Self::Insert(i, deck) => app.library.record_play(i, deck, true),
            Self::Remove(index) => {
                if !app.library.remove_history(index) {
                    return;
                }
                update_current_play(ui, |slot| match slot.cmp(&index) {
                    std::cmp::Ordering::Less => Some((None, slot)),
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some((None, slot - 1)),
                });
                true
            }
        };
        if changed {
            app.mark_dirty();
        }
    }
}

// History slots identify plays, including repeated plays of the same track.
fn update_current_play(ui: &Ui, change: impl FnOnce(usize) -> Option<Entry>) {
    let row = row::selection_id();
    let history = row.with("history entry");
    ui.data_mut(|data| {
        let current = data.get_temp::<Option<Entry>>(history).flatten();
        if let Some((None, slot)) = current {
            if let Some(entry) = change(slot) {
                data.insert_temp(history, Some(entry));
            } else {
                data.remove::<Option<Entry>>(history);
                data.remove::<usize>(row);
            }
        }
    });
}

// Release commits the edit. The decoder can finish during a held press.
fn held(button: &Response) -> bool {
    button.is_pointer_button_down_on() && button.ctx.input(|i| i.pointer.primary_down())
}

pub(super) fn menu(ui: &mut Ui, app: &Studio, row: usize, list: Option<List>) -> Option<Edit> {
    let queued = app.library.prepared().contains(&row);
    let mut edit = None;
    let toggle = ui.button(if queued {
        "Remove from Prepare"
    } else {
        "Add to Prepare"
    });
    if toggle.clicked() {
        edit = Some(if queued {
            Edit::Unqueue(row)
        } else {
            Edit::Queue(row)
        });
        ui.close();
    } else if queued && held(&toggle) {
        edit = Some(Edit::ClaimRemoval(row));
    }
    if matches!(list, Some(List::History(Some(_)))) {
        return edit;
    }
    ui.horizontal(|ui| {
        ui.label("Insert in History");
        for (deck, name) in NAMES.iter().take(app.count).enumerate() {
            if ui
                .button(*name)
                .on_hover_text(format!("Insert a manual entry on deck {name}"))
                .clicked()
            {
                edit = Some(Edit::Insert(row, deck));
                ui.close();
            }
        }
    });
    edit
}

pub(super) fn remove(ui: &mut Ui, rect: Rect, list: List, row: usize, slot: usize) -> Option<Edit> {
    let (edit, tip) = match list {
        List::Prepare => (Edit::Unqueue(row), "Remove from Prepare only"),
        List::History(None) => (
            Edit::Remove(slot),
            "Remove this play from the current session only",
        ),
        List::History(Some(_)) => return None,
    };
    let remove = button(ui, rect, "remove entry", "Remove", SUB, CTRL).on_hover_text(tip);
    if remove.clicked() {
        Some(edit)
    } else if list == List::Prepare && held(&remove) {
        Some(Edit::ClaimRemoval(row))
    } else {
        None
    }
}

pub(super) fn tabs(
    ui: &mut Ui,
    rect: Rect,
    app: &mut Studio,
    browse: &mut crates::Browse,
    tabs: f32,
) -> bool {
    let mut clearing = false;
    let before = browse.list;
    let end = rect.right();
    for (name, x, list) in [
        ("Prepare", tabs, List::Prepare),
        ("History", tabs + 78., List::History(None)),
    ] {
        let selected = matches!(browse.list, Some(List::History(_))) && list == List::History(None)
            || browse.list == Some(list);
        let tab = button(
            ui,
            r(x, rect.top(), 74., 24.),
            name,
            name,
            INK,
            if selected { BLUE } else { CTRL },
        );
        if list == List::Prepare
            && let Some(row) = drag::track_target(ui, &tab)
        {
            if app.library.prepared().contains(&row) {
                app.message = "Already in Prepare".into();
            } else if row < app.library.rows.len() {
                Edit::Queue(row).apply(app, ui);
                app.message = "Added to Prepare".into();
            }
        }
        if tab.clicked() {
            browse.open = false;
            browse.reveal = None;
            browse.list = Some(list);
        }
    }
    let session_rect = r(end - 332., rect.top(), 136., 24.);
    if browse.list == Some(List::Prepare) && !app.library.prepared().is_empty() {
        let clear = button(
            ui,
            session_rect,
            "clear prepare",
            "Clear Prepare…",
            SUB,
            CTRL,
        );
        Popup::menu(&clear).show(|ui| {
            ui.label("Clear the entire queue, including hidden tracks?");
            let confirm = ui.button("Clear Prepare");
            clearing = held(&confirm) || confirm.clicked();
            if clearing {
                app.cancel_prepared_advance(None);
            }
            if confirm.clicked() {
                app.library.clear_prepare();
                app.mark_dirty();
                ui.close();
            }
        });
    }
    if let Some(List::History(session)) = browse.list {
        let name = session.map_or_else(|| "Current ▾".into(), |i| format!("Set {} ▾", i + 1));
        let opener = button(ui, session_rect, "session", &name, INK, CTRL)
            .on_hover_text("Change session, start a new one or export CSV");
        Popup::menu(&opener).show(|ui| {
            if ui
                .selectable_label(session.is_none(), "Current session")
                .clicked()
            {
                browse.list = Some(List::History(None));
                ui.close();
            }
            ScrollArea::vertical().max_height(155.).show(ui, |ui| {
                for (i, past) in app.library.sessions().iter().enumerate().rev() {
                    let caption = format!(
                        "Set {} · {} · {} plays",
                        i + 1,
                        history_export::local_time(past.at_ms),
                        past.entries.len()
                    );
                    if ui.selectable_label(session == Some(i), caption).clicked() {
                        browse.list = Some(List::History(Some(i)));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(
                    session.is_none() && !app.library.history().is_empty(),
                    Button::new("New session"),
                )
                .on_hover_text("Save this session and start an empty one")
                .clicked()
                && app.library.archive_history()
            {
                let archived = app.library.sessions().len() - 1;
                update_current_play(ui, |slot| Some((Some(archived), slot)));
                app.mark_dirty();
                ui.close();
            }
            history_export::button(ui, app, session);
        });
    }
    if browse.list != before {
        ui.data_mut(|d| d.insert_temp(ui.id().with("crate browser"), browse.clone()));
        ui.ctx().request_repaint();
    }
    clearing
}

#[test]
fn history_selection_does_not_transfer_to_another_play_of_the_same_track() {
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            let mut app = Studio::new(2, None, false).unwrap();
            let song = app.library.add("club.wav".into());
            for deck in [0, 1, 0] {
                assert!(app.library.record_play(song, deck, true));
            }
            let history = Some(List::History(None));
            navigation::select(ui, history, song, 1);
            Edit::Remove(0).apply(&mut app, ui);
            assert_eq!(app.library.history()[0].deck, 1);
            assert!(navigation::selected(ui, history, song, 0));
            assert!(!navigation::selected(ui, history, song, 1));

            Edit::Remove(0).apply(&mut app, ui);
            assert_eq!(app.library.history()[0].deck, 0);
            assert!(!navigation::selected(ui, history, song, 0));
            assert!(!navigation::selected(ui, None, song, 0));

            navigation::select(ui, None, song, 0);
            Edit::Remove(0).apply(&mut app, ui);
            assert!(navigation::selected(ui, None, song, 0));
        });
    });
}
