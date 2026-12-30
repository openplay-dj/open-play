pub mod analysis;
mod analysis_import;
pub use analysis_import::ImportAnalysis;
mod autoplay;
mod backup;
mod decode;
mod export;
mod folders;
pub(crate) use folders::scan::supported as supported_audio;
mod relink;
pub mod relocate;
pub use folders::{CrateEdit, Destination};
mod banks;
pub mod gain;
mod install;
mod loading;
mod manual;
pub mod midi;
mod output;
mod pads;
mod performance;
mod persistence;
pub(crate) use persistence::Quit;
mod pitch;
mod pitch_play;
mod preparation;
mod retirement;
mod scratch;
pub use scratch::PlatterSpeed;
pub mod session;
mod setlist;
mod tap;
pub mod timing;
mod transport;
use crate::{
    audio::Audio,
    engine::Deck,
    library::Library,
    media::{self, Track},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
};
use transport::CueSource;

struct Decoded {
    from_alternate: bool,
    level: Option<crate::loudness::Level>,
    key_issue: Option<crate::key::Rejection>,
    track: Track,
    digest: [u8; 32],
}

struct Job {
    index: usize,
    path: PathBuf,
    relink_revision: Option<u64>,
    background: Option<u64>,
    selection: Option<analysis::Request>,
    result: Receiver<Result<Decoded, String>>,
}

pub struct Studio {
    pub(crate) startup: Option<crate::view::startup::Startup>,
    autoplay: autoplay::Autoplay,
    backup_io: Option<backup::Job>,
    pub(crate) backup_error: Option<String>,
    staged_backup: Option<Library>,
    session_load: session::SessionLoad,
    pub midi: midi::Midi,
    manual: [manual::Memory; 4],
    pub audio: Audio,
    pub(crate) outputs: crate::audio::routing::Driver,
    pub audible: bool,
    pub cue_output: bool,
    pub count: usize,
    pub active_deck: Option<usize>,
    pub library: Library,
    pub loaded: [Option<PathBuf>; 4],
    taps: [tap::TapTempo; 4],
    tap_epoch: std::time::Instant,
    pub scratch: crate::view::scratch::Gesture,
    pub rolls: crate::view::roll::Holds,
    pub censor_hold: Option<crate::view::slip::Hold>,
    pub pitch_play: crate::view::pitch_play::State,
    pub pitch_cue: [usize; 4],
    pub pitch: [crate::view::tempo::PitchRange; 4],
    pub deck_epoch: [u64; 4],
    pub pending: [Option<usize>; 4],
    pub held: [bool; 4],
    cue_source: [CueSource; 4],
    pub search: String,
    pub message: String,
    pub failed: std::collections::HashSet<usize>,
    pub phase: bool,
    pub zoom: f64,
    pub lanes: [crate::wave::Scroll; 4],
    pub pads: Option<usize>,
    pub scratch_bank: usize,
    pub show_banks: bool,
    bank_loads: [Option<banks::Load>; 4],
    pub generation: u64,
    pub changed_row: Option<(u64, usize)>,
    pub drift: crate::view::timing::DriftCheck,
    pub editor: Option<(usize, f64)>,
    pub save_error: Option<String>,
    imports: std::collections::VecDeque<folders::Batch>,
    folders: folders::Folders,
    pub relocation: relocate::Relocation,
    queue: BTreeMap<usize, Option<analysis::Request>>,
    visible_preview: Option<usize>,
    preview_priority: std::collections::BTreeSet<usize>,
    analysis: analysis::Progress,
    pub preparation_paused: bool,
    preparation_epoch: u64,
    refill: std::ops::Range<usize>,
    job: Option<Job>,
    saved_selection: Option<usize>,
    dirty: bool,
    batch_dirty: bool,
    gain_pointer_down: bool,
    gain_changed: Option<std::time::Instant>,
    last_write: std::time::Instant,
    temporary: bool,
    pub(crate) quit: Quit,
    writer: Option<persistence::Writer>,
    retire: mpsc::SyncSender<Arc<Track>>,
    unloaded: [Option<Arc<Track>>; 4],
    pub(crate) picker: crate::view::browser::picker::Picker,
}

pub fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Studio {
    pub fn mixer_settings(&mut self, settings: crate::engine::MixerSettings) {
        if settings.valid() && settings != self.library.mixer.settings {
            self.midi.mixer_settings(settings);
            self.audio.edit(|e| e.apply_mixer(settings));
            self.library.mixer.settings = settings;
            self.dirty = true;
        }
    }
    pub fn set_route(&mut self, d: usize, route: crate::engine::Route) {
        if let Some(current) = self.library.routes.get_mut(d)
            && *current != route
        {
            self.audio.edit(|e| e.decks[d].route = route);
            *current = route;
            self.dirty = true;
        }
    }
    #[cfg(test)]
    pub fn new(count: usize, file: Option<PathBuf>, audible: bool) -> Result<Self, String> {
        Self::with_cue(count, file, audible, false)
    }

    pub fn with_cue(
        count: usize,
        file: Option<PathBuf>,
        audible: bool,
        cue_output: bool,
    ) -> Result<Self, String> {
        let cue_output = cue_output && audible;
        let temporary = file.is_none();
        let library = Library::open(file)?;
        // Keep the last release of large sample buffers off both the renderer and mixer.
        let (retire, retired) = mpsc::sync_channel::<Arc<Track>>(4);
        std::thread::Builder::new()
            .name("open-play-retire".into())
            .spawn(move || {
                for track in retired {
                    drop(track);
                }
            })
            .map_err(|e| format!("Cannot start buffer cleanup: {e}"))?;
        let audio = Audio::with_cue(audible, cue_output)?;
        audio.edit(|e| {
            e.apply_mixer(library.mixer.settings);
            e.bar_sync = library.bar_sync;
            for (deck, route) in e.decks.iter_mut().zip(library.routes) {
                deck.route = route;
                deck.division = library.division;
            }
        });
        Ok(Self {
            startup: None,
            retire,
            relocation: Default::default(),
            unloaded: Default::default(),
            picker: Default::default(),
            autoplay: Default::default(),
            backup_io: None,
            backup_error: None,
            staged_backup: None,
            session_load: Default::default(),
            midi: Default::default(),
            manual: Default::default(),
            audio,
            outputs: Default::default(),
            audible,
            cue_output,
            count,
            active_deck: Some(0),
            saved_selection: library.selected_row,
            library,
            loaded: Default::default(),
            taps: Default::default(),
            tap_epoch: std::time::Instant::now(),
            scratch: Default::default(),
            rolls: Default::default(),
            censor_hold: None,
            pitch: Default::default(),
            pitch_play: Default::default(),
            pitch_cue: [0; 4],
            deck_epoch: [0; 4],
            pending: [None; 4],
            held: [false; 4],
            cue_source: [CueSource::Pointer; 4],
            search: String::new(),
            message: String::new(),
            failed: Default::default(),
            phase: false,
            zoom: 4.,
            lanes: Default::default(),
            pads: None,
            scratch_bank: 0,
            show_banks: false,
            bank_loads: [None; 4],
            generation: 0,
            changed_row: None,
            editor: None,
            drift: Default::default(),
            save_error: None,
            imports: Default::default(),
            folders: Default::default(),
            queue: BTreeMap::new(),
            visible_preview: None,
            preview_priority: Default::default(),
            analysis: Default::default(),
            preparation_paused: false,
            preparation_epoch: 0,
            refill: 0..0,
            job: None,
            dirty: false,
            batch_dirty: false,
            gain_pointer_down: false,
            gain_changed: None,
            last_write: std::time::Instant::now(),
            temporary,
            quit: Quit::Open,
            writer: None,
        })
    }

    pub fn set_count(&mut self, n: usize) {
        if n == 2 && self.audio.edit(|e| e.decks[2..].iter().any(|d| d.playing)) {
            self.message = "Pause C and D before switching to two decks.".into();
            return;
        }
        if n == 2 {
            for i in 2..4 {
                self.cancel_autoplay(i);
                self.end_scratch(i);
                self.midi.reset(i);
            }
            self.cancel_hidden_loads();
            self.pads = None;
            if self.editor.is_some_and(|(d, _)| d >= 2) {
                self.editor = None;
            }
            self.audio.edit(|e| {
                for deck in &mut e.decks[2..] {
                    if deck.slicing() {
                        deck.end_roll();
                    }
                }
                e.decks[2].take_natural_end();
                e.decks[3].take_natural_end();
                e.unsync(2);
                e.unsync(3);
                e.transport_changed();
            });
        }
        (self.count..n).for_each(|d| self.midi.invalidate(d));
        self.active_deck = self.active_deck.filter(|&d| d < n);
        self.count = n;
        self.message.clear();
    }
}
