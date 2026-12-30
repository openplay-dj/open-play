use super::{Arc, Deserialize, Library, Serialize};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    pub row: usize,
    pub deck: usize,
    pub at_ms: u64,
    pub manual: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub at_ms: u64,
    pub entries: Arc<Vec<Play>>,
}

fn valid_time(ms: u64) -> bool {
    i64::try_from(ms)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .is_some_and(|dt| dt.checked_add_signed(chrono::TimeDelta::days(1)).is_some())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Library {
    pub(super) fn validate_setlist(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for &row in self.prepared() {
            if row >= self.rows.len() || !seen.insert(row) {
                return Err("Invalid or repeated track in Prepare.".into());
            }
        }
        let invalid = |play: &Play| {
            play.row >= self.rows.len() || play.deck >= self.routes.len() || !valid_time(play.at_ms)
        };
        if self.history.iter().any(invalid) {
            return Err("Invalid track or deck in History.".into());
        }
        for session in self.sessions() {
            if !valid_time(session.at_ms)
                || session.entries.is_empty()
                || session.entries.iter().any(invalid)
            {
                return Err("Invalid archived History session.".into());
            }
        }
        Ok(())
    }

    pub fn prepared(&self) -> &[usize] {
        &self.prepared
    }

    pub fn history(&self) -> &[Play] {
        &self.history
    }

    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    pub fn archive_history(&mut self) -> bool {
        if self.history.is_empty() {
            return false;
        }
        Arc::make_mut(&mut self.sessions).push(Session {
            at_ms: now_ms(),
            entries: std::mem::take(&mut self.history),
        });
        true
    }

    pub fn add_to_prepare(&mut self, row: usize) -> bool {
        if row >= self.rows.len() || self.prepared.contains(&row) {
            return false;
        }
        Arc::make_mut(&mut self.prepared).push(row);
        true
    }

    pub(crate) fn queue_tracks(&mut self, tracks: Vec<usize>) -> usize {
        if let [row] = tracks.as_slice() {
            return self.add_to_prepare(*row) as usize;
        }
        let mut seen: HashSet<_> = self.prepared.iter().copied().collect();
        let before = self.prepared.len();
        let extra = tracks
            .into_iter()
            .filter(|&i| i < self.rows.len() && seen.insert(i));
        Arc::make_mut(&mut self.prepared).extend(extra);
        self.prepared.len() - before
    }

    pub fn clear_prepare(&mut self) {
        self.prepared = Arc::default();
    }

    pub fn remove_from_prepare(&mut self, row: usize) -> bool {
        let Some(index) = self.prepared.iter().position(|&id| id == row) else {
            return false;
        };
        Arc::make_mut(&mut self.prepared).remove(index);
        true
    }

    pub fn record_play(&mut self, row: usize, deck: usize, manual: bool) -> bool {
        if row >= self.rows.len() || deck >= self.routes.len() {
            return false;
        }
        Arc::make_mut(&mut self.history).push(Play {
            row,
            deck,
            at_ms: now_ms(),
            manual,
        });
        if !manual {
            let track = self.edit_row(row);
            track.plays = track.plays.saturating_add(1);
            if !self.retain_prepared {
                self.remove_from_prepare(row);
            }
        }
        true
    }

    pub fn remove_history(&mut self, index: usize) -> bool {
        if index >= self.history.len() {
            return false;
        }
        Arc::make_mut(&mut self.history).remove(index);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn prepare_and_history_backup_roundtrip_rejects_bad_rows() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("openplay-setlist-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("setlist.json");
        let song = root.join("offline.wav");
        fs::write(&file, r#"{"version":1,"rows":[]}"#).unwrap();
        let mut library = Library::open(Some(file.clone()))?;
        assert!(!library.retain_prepared);
        let row = library.add(song.clone());
        assert!(library.add_to_prepare(row));
        assert!(!library.add_to_prepare(row));
        assert!(!library.add_to_prepare(row + 1));
        assert!(!library.record_play(row, 4, false));
        assert!(library.record_play(row, 3, true));
        assert_eq!(library.prepared(), &[row]);

        let save = library.save_task();
        assert!(library.record_play(row, 0, false));
        assert!(library.prepared().is_empty());
        save()?;
        let prior = Library::open(Some(file.clone()))?;
        assert_eq!(prior.prepared(), &[row]);
        assert_eq!(prior.history(), &library.history()[..1]);
        assert!(prior.history()[0].manual);
        assert_eq!(prior.rows[row].plays, 0);

        library.retain_prepared = true;
        assert!(library.add_to_prepare(row));
        assert!(library.record_play(row, 2, false));
        let backup = root.join("backup.json");
        library.export_backup(&backup)?;
        let mut staged = Library::read_backup(&backup)?;
        assert_eq!(staged.index(&song), Some(row));
        assert!(!song.exists());
        assert!(staged.retain_prepared);
        assert_eq!(staged.prepared(), &[row]);
        assert_eq!(staged.history(), library.history());
        assert_eq!(staged.history().len(), 3);
        assert!(staged.remove_history(1));
        assert_eq!(staged.rows[row].plays, 2);
        assert_eq!(staged.history()[1].deck, 2);
        assert!(!staged.remove_history(2));

        assert!(library.archive_history());
        assert!(!library.archive_history());
        assert!(library.record_play(row, 1, false));
        assert!(library.archive_history());
        library.save()?;
        let reopened = Library::open(Some(file.clone()))?;
        assert!(reopened.history().is_empty());
        assert_eq!(reopened.rows[row].plays, 3);
        assert_eq!(reopened.prepared(), &[row]);
        assert_eq!(reopened.sessions(), library.sessions());
        assert_eq!(reopened.sessions()[0].entries.len(), 3);
        assert_eq!(reopened.sessions()[1].entries[0].deck, 1);
        assert_eq!(Library::read_backup(&file)?.sessions(), library.sessions());

        for (field, invalid) in [
            (
                "sessions",
                json!([{"at_ms":0,"entries":[{"row":1,"deck":0,"at_ms":0,"manual":true}]}]),
            ),
            ("sessions", json!([{"at_ms":0,"entries":[]}])),
            ("prepared", json!([0, 0])),
            ("prepared", json!([1])),
            (
                "history",
                json!([{"row":0,"deck":0,"at_ms":u64::MAX,"manual":true}]),
            ),
            (
                "history",
                json!([{"row":1,"deck":0,"at_ms":0,"manual":true}]),
            ),
            (
                "history",
                json!([{"row":0,"deck":4,"at_ms":0,"manual":false}]),
            ),
        ] {
            let mut data = serde_json::to_value(&library).unwrap();
            data[field] = invalid;
            fs::write(&file, data.to_string()).unwrap();
            assert!(Library::open(Some(file.clone())).is_err());
            assert!(Library::read_backup(&file).is_err());
        }
        fs::remove_dir_all(root).unwrap();
        Ok(())
    }
}
