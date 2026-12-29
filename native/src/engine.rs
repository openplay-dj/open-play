mod curves;
use curves::level;
mod end;
mod fade;
mod filter;
mod jog;
mod loops;
mod manual;
mod master_output;
mod mixer;
pub use curves::MixerSettings;
mod monitor;
mod output_change;
mod performance;
mod pitch;
mod pitch_play;
mod quantize;
pub use quantize::Division;
mod render;
mod repeat;
mod reverse;
mod roll;
mod scratch;
mod seek;
mod slip;
mod sync;
#[cfg(test)]
mod tests;
use crate::{grid::Grid, media::Track};
use fade::Fade;
use loops::LoopRegion;
use mixer::Mixer;
pub use mixer::Route;
use std::sync::Arc;

pub struct Engine {
    pub(crate) recording: Option<crate::recording::Tap>,
    pub decks: [Deck; 4],
    pub crossfade: f32,
    pub mixer: MixerSettings,
    pub cue_mix: f32,
    pub cue_level: f32,
    pub cue_master: bool,
    pub cue_split: bool,
    monitor: monitor::Monitor,
    pub master: f32,
    pub(crate) master_output: master_output::MasterOutput,
    pub master_peak: f32,
    pub bar_sync: bool,
    pub master_deck: Option<usize>,
    linked_bpm: Option<f64>,
    pub peaks: [f32; 4],
}

impl Default for Engine {
    fn default() -> Self {
        pitch::prepare();
        Self {
            recording: None,
            decks: Default::default(),
            crossfade: 0.,
            mixer: Default::default(),
            cue_mix: 0.5,
            cue_level: 0.1,
            cue_master: false,
            cue_split: false,
            monitor: Default::default(),
            master: 0.7,
            master_output: Default::default(),
            master_peak: 0.,
            bar_sync: false,
            master_deck: None,
            linked_bpm: None,
            peaks: [0.; 4],
        }
    }
}

pub struct Deck {
    pub track: Option<Arc<Track>>,
    pub grid: Option<Arc<Grid>>,
    pub key_lock: bool,
    pub key_shift: i8,
    pub key_sync: bool,
    pitch_ratio: f64,
    reader: pitch::Reader,
    pub synced: bool,
    pub sync_loss: Option<&'static str>,
    pub slip: bool,
    overlay: slip::Overlay,
    scratch: scratch::Scratch,
    pub reverse: bool,
    pub repeat: bool,
    pub quantize: bool,
    pub division: Division,
    pub loop_beats: u8,
    region: Option<LoopRegion>,
    roll: roll::Roll,
    pending_in: Option<f64>,
    armed: bool,
    stopped: bool,
    natural_end: bool,
    fade: Option<Fade>,
    pub position: f64,
    pub playing: bool,
    started: u64,
    pub rate: f64,
    pub bend: f64,
    jog: jog::Bends,
    pub gain: f32,
    pub muted: bool,
    pub headphone: bool,
    pub trim_db: f32,
    pub track_gain_db: f32,
    pub route: Route,
    pub filter: f32,
    pub eq: [f32; 3],
    cue: f64,
    audition: bool,
    pitch_return: Option<f64>,
    mixer: Mixer,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            track: None,
            grid: None,
            key_lock: false,
            key_shift: 0,
            key_sync: false,
            pitch_ratio: 1.,
            reader: Default::default(),
            synced: false,
            sync_loss: None,
            slip: false,
            overlay: Default::default(),
            scratch: Default::default(),
            reverse: false,
            repeat: false,
            quantize: true,
            division: Division::default(),
            loop_beats: 4,
            region: None,
            roll: Default::default(),
            pending_in: None,
            armed: false,
            stopped: true,
            natural_end: false,
            fade: None,
            position: 0.,
            playing: false,
            started: 0,
            rate: 1.,
            bend: 0.,
            jog: Default::default(),
            gain: 0.8,
            muted: false,
            headphone: false,
            trim_db: 0.,
            track_gain_db: 0.,
            route: Route::Auto,
            eq: [0.; 3],
            filter: 0.,
            cue: 0.,
            audition: false,
            pitch_return: None,
            mixer: Mixer::default(),
        }
    }
}

impl Deck {
    fn frames(&self) -> f64 {
        self.track.as_ref().map_or(0., |t| t.samples.len() as f64)
    }

    pub fn load(&mut self, track: Arc<Track>) {
        self.stop();
        self.grid = track.grid.clone();
        self.track = Some(track);
        self.track_gain_db = 0.;
        self.key_shift = 0;
        self.pitch_ratio = 1.;
        self.key_sync = false;
        self.slip = false;
        self.reverse = false;
        self.repeat = false;
        self.rate = 1.;
        self.cue = 0.;
    }

    pub fn toggle(&mut self) {
        self.natural_end = false;
        self.end_scratch();
        if self.playing || self.slicing() {
            if self.audition {
                self.audition = false;
                self.pitch_return = None;
            } else {
                self.pause();
            }
        } else if self.frames() > 0. {
            self.audition = false;
            self.pitch_return = None;
            self.rewind_for_play();
            self.stopped = false;
            self.begin_playback();
        }
    }

    pub fn pause(&mut self) {
        self.natural_end = false;
        self.playing = false;
        self.scratch = Default::default();
        self.overlay = Default::default();
        self.reader = Default::default();
        self.roll = Default::default();
        self.fade = None;
        self.armed = self.synced;
        self.clear_bends();
        self.audition = false;
        self.pitch_return = None;
        self.mixer = Mixer::default();
    }

    pub fn stop(&mut self) {
        self.region = None;
        self.pending_in = None;
        self.stopped = true;
        self.leave();
        self.pause();
        self.position = 0.;
    }

    pub fn seek(&mut self, fraction: f64) {
        self.natural_end = false;
        if !fraction.is_finite() {
            return;
        }
        self.scratch = Default::default();
        self.overlay = Default::default();
        self.reader = Default::default();
        self.roll = Default::default();
        self.fade = None;
        self.region = None;
        self.position = fraction.clamp(0., 1.) * self.frames();
        self.audition = false;
        self.pitch_return = None;
        if !reverse::available(self.reverse, self.position, self.frames()) {
            self.pause();
        }
    }

    pub fn cue_down(&mut self) {
        self.natural_end = false;
        if self.audition || self.frames() == 0. {
            return;
        }
        self.scratch = Default::default();
        self.overlay = Default::default();
        self.reader = Default::default();
        self.roll = Default::default();
        self.region = None;
        self.pending_in = None;
        if self.playing || self.position >= self.frames() {
            self.pause();
            self.position = self.cue;
        } else if self.position != self.cue {
            self.cue = self.cue_position();
            self.position = self.cue;
        } else {
            self.rewind_for_play();
            self.audition = true;
            self.stopped = false;
            self.begin_playback();
        }
    }

    pub fn auditioning(&self) -> bool {
        self.audition && !self.pitch_audition()
    }

    pub fn cue_up(&mut self) {
        if self.pitch_audition() {
            self.release_pitch();
        } else if self.audition {
            self.pause();
            self.position = self.cue;
        }
    }

    pub fn cue_fraction(&self) -> f64 {
        self.cue / self.frames().max(1.)
    }

    pub fn fraction(&self) -> f64 {
        self.display_position() / self.frames().max(1.)
    }
}
