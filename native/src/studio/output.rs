use super::Studio;
use crate::{audio::routing::Route, recording::Status};

impl Studio {
    pub(crate) fn output_blocker(&self) -> Option<&'static str> {
        if matches!(
            self.audio.record_status(),
            Status::Recording { .. } | Status::Finishing
        ) {
            Some("Stop recording and wait for the take to save.")
        } else if self.pending.iter().any(Option::is_some)
            || self.autoplay_waiting()
            || self.staged_backup.is_some()
        {
            Some("Finish loading or restoring before changing output.")
        } else if self.held.contains(&true) || self.audio.edit(|e| e.output_busy()) {
            Some("Pause all decks and release held controls first.")
        } else {
            None
        }
    }

    pub(crate) fn change_output(&mut self, route: Option<&Route>) -> Result<(), String> {
        if let Some(reason) = self.output_blocker() {
            return Err(reason.into());
        }
        let lost = self.audio.failed();
        if self.audio.route() == route && !lost {
            return Ok(());
        }
        let next = (self.outputs.open)(route)?;
        if next.route() != route {
            return Err("The requested output is unavailable. Scan again.".into());
        }
        self.audio.replace(next)?;
        self.audible = route.is_some();
        self.cue_output = route.is_some_and(|r| r.cue);
        self.reset_drops();
        self.cancel_advances();
        if lost {
            self.set_autoplay(false);
        }
        for d in 0..4 {
            self.midi.invalidate(d);
        }
        Ok(())
    }
}
