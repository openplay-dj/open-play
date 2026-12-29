use super::*;
use crate::media::Track;

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub decks: [Channel; 4],
    pub end_seen: bool,
    pub crossfade: f32,
    pub cue_mix: f32,
    pub cue_level: f32,
    pub cue_master: bool,
    pub cue_split: bool,
    pub master: f32,
    pub meter: [f32; 3],
    pub mixer: crate::engine::MixerSettings,
}

#[derive(Clone)]
pub(crate) struct Channel {
    pub grid: Option<Arc<crate::grid::Grid>>,
    pub synced: bool,
    pub bar_compatible: bool,
    pub sync_loss: Option<&'static str>,
    pub loop_beats: f64,
    pub manual: bool,
    pub reverse: bool,
    pub slip: bool,
    pub slip_reverse: bool,
    pub slip_loop: bool,
    pub censoring: bool,
    pub rolling: bool,
    pub repeat: bool,
    pub pitch_audition: bool,
    pub headphone: bool,
    pub key_lock: bool,
    pub key_shift: i8,
    pub key_sync: bool,
    pub quantize: bool,
    pub loop_in: Option<f64>,
    pub region: Option<(f64, f64)>,
    pub leader: bool,
    pub track: Option<Arc<Track>>,
    pub position: f64,
    pub fraction: f64,
    pub cue: f64,
    pub playing: bool,
    pub can_drop: bool,
    pub rate: f64,
    pub bend: f64,
    pub eq: [f32; 3],
    pub filter: f32,
    pub gain: f32,
    pub peak: f32,
    pub muted: bool,
    pub trim_db: f32,
    pub route: crate::engine::Route,
}

impl Audio {
    // Only the UI owns the previous snapshot. An edit discards it before
    // locking, so a replaced deck can never reappear on a later busy frame.
    pub(crate) fn display(
        &self,
        passive: bool,
        read: impl FnOnce(&Engine) -> Snapshot,
    ) -> (Snapshot, bool) {
        let fresh = if passive
            && !self.failed()
            && let Some(mut last) = self.previous.take()
        {
            #[cfg(any(test, feature = "window-trace"))]
            let now = Instant::now();
            match self.engine.try_lock() {
                Ok(engine) => {
                    #[cfg(any(test, feature = "window-trace"))]
                    crate::checks::cost::record_lock(now.elapsed());
                    let s = read(&engine);
                    drop(engine);
                    s
                }
                Err(std::sync::TryLockError::WouldBlock) if !self.failed() => {
                    // A long block can cover several hover paints. Edits invalidate
                    // the cache. Never replay a peak, drop target or Autoplay event.
                    #[cfg(any(test, feature = "window-trace"))]
                    crate::checks::cost::defer();
                    last.end_seen = false;
                    last.meter.fill(0.);
                    for deck in &mut last.decks {
                        deck.can_drop = false;
                        deck.peak = 0.;
                    }
                    self.previous.set(Some(last.clone()));
                    return (last, true);
                }
                Err(_) => self.edit(|e| read(e)),
            }
        } else {
            self.edit(|e| read(e))
        };
        self.previous.set(Some(fresh.clone()));
        (fresh, false)
    }
}
