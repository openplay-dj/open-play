use super::Row;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Label {
    name: String,
    color: Option<[u8; 3]>,
}

// Allocate only for tracks with custom labels. The two banks mirror cues and loops.
pub(super) type Labels = [[Option<Label>; 8]; 2];

fn valid_name(name: &str) -> bool {
    name == name.trim() && !name.contains(char::is_control) && name.chars().count() <= 40
}

impl Row {
    fn pad_time(&self, loops: bool, slot: usize) -> Option<f64> {
        if loops {
            self.loops[slot].map(|range| range[0])
        } else {
            self.cues[slot]
        }
    }

    pub(super) fn valid_pad_labels(&self) -> bool {
        self.pad_labels.as_deref().is_none_or(|labels| {
            labels.iter().enumerate().all(|(bank, slots)| {
                slots.iter().enumerate().all(|(i, label)| {
                    label.as_ref().is_none_or(|l| {
                        self.pad_time(bank == 1, i).is_some()
                            && valid_name(&l.name)
                            && (!l.name.is_empty() || l.color.is_some())
                    })
                })
            })
        })
    }

    // Chronological display never rewrites the musician's manual pad positions.
    pub fn pad_order(&self, loops: bool, chronological: bool) -> [usize; 8] {
        let mut order = std::array::from_fn(|i| i);
        if chronological {
            let time = |i| self.pad_time(loops, i).unwrap_or(f64::INFINITY);
            order.sort_by(|&a, &b| time(a).total_cmp(&time(b)));
        }
        order
    }

    pub fn pad_label(&self, loops: bool, slot: usize) -> (&str, Option<[u8; 3]>) {
        self.pad_labels
            .as_deref()
            .and_then(|labels| labels[usize::from(loops)].get(slot))
            .and_then(Option::as_ref)
            .map_or(("", None), |label| (label.name.as_str(), label.color))
    }

    pub fn set_pad_label(
        &mut self,
        loops: bool,
        slot: usize,
        name: &str,
        color: Option<[u8; 3]>,
    ) -> Result<(), String> {
        if slot >= 8 {
            return Err("Choose a pad from A to H.".into());
        }
        let name = name.trim();
        let bank = usize::from(loops);
        if name.is_empty() && color.is_none() {
            if let Some(labels) = &mut self.pad_labels {
                labels[bank][slot] = None;
                if labels.iter().flatten().all(Option::is_none) {
                    self.pad_labels = None;
                }
            }
            return Ok(());
        }
        if self.pad_time(loops, slot).is_none() {
            return Err("Save a cue or loop before naming the pad.".into());
        }
        if !valid_name(name) {
            return Err("Use a single line of up to 40 characters.".into());
        }
        let labels = self.pad_labels.get_or_insert_default();
        labels[bank][slot] = Some(Label {
            name: name.into(),
            color,
        });
        Ok(())
    }

    pub fn swap_pads(&mut self, loops: bool, a: usize, b: usize) {
        if a >= 8 || b >= 8 || a == b {
            return;
        }
        if loops {
            self.loops.swap(a, b);
        } else {
            self.cues.swap(a, b);
        }
        if let Some(labels) = &mut self.pad_labels {
            labels[usize::from(loops)].swap(a, b);
        }
    }
}

#[test]
fn pad_labels_follow_swaps_and_persist_without_changing_manual_order() -> Result<(), String> {
    use super::{Library, fs};
    let root = std::env::temp_dir().join(format!("open-play-pad-labels-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("library.json");
    let open = || Library::open(Some(file.clone()));
    let mut lib = open()?;
    let id = lib.add(root.join("offline.wav"));
    lib.save()?;
    let mut lib = open()?;
    assert!(!lib.playback_shift && !lib.chronological_pads);
    lib.playback_shift = true;
    lib.chronological_pads = true;
    let row = lib.edit_row(id);
    assert!(row.set_pad_label(false, 0, "Orphan", None).is_err());
    row.cues[0] = Some(8.);
    row.cues[3] = Some(2.);
    row.cues[4] = Some(2.);
    row.loops[0] = Some([6., 7.]);
    row.loops[3] = Some([1., 5.]);
    let blue = Some([12, 45, 230]);
    row.set_pad_label(false, 0, "  Drop  ", blue)?;
    row.set_pad_label(true, 0, "Drums", None)?;
    assert!(row.set_pad_label(false, 0, &"é".repeat(41), None).is_err());
    row.swap_pads(false, 0, 7);
    row.swap_pads(true, 0, 3);
    lib.save()?;
    let mut saved = open()?;
    assert!(saved.chronological_pads && saved.playback_shift);
    let row = saved.edit_row(id);
    assert_eq!(row.pad_order(false, true), [3, 4, 7, 0, 1, 2, 5, 6]);
    assert_eq!(row.pad_order(true, true), [0, 3, 1, 2, 4, 5, 6, 7]);
    assert_eq!(row.pad_order(false, false), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(row.cues[7], Some(8.));
    assert_eq!(row.pad_label(false, 7), ("Drop", blue));
    assert_eq!(row.loops[3], Some([6., 7.]));
    assert_eq!(row.pad_label(true, 3), ("Drums", None));
    row.cues[7] = None;
    saved.save()?;
    assert!(open().is_err());
    saved.edit_row(id).set_pad_label(false, 7, "", None)?;
    saved.save()?;
    assert_eq!(open()?.rows[id].pad_label(false, 7), ("", None));
    fs::remove_dir_all(root).unwrap();
    Ok(())
}
