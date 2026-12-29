# Port the existing Open Play app

Use the shipping workflow in [the deck actions](../prototype/app.js), its imported modules and the [desktop host](../desktop/) as the source of behavior. Keep one workspace with two or four decks. Keep the current app available while each part moves to Rust. Preserve the UI vocabulary, controls, preview lanes, original files and channel ownership. Keep native storage separate until migration is explicit.

For each feature, trace the action from the existing control through transport, persistence and failure paths. Carry its expected behavior and useful fixtures into Rust. Record the smallest observable comparison and any intentional differences. Fix defects in that path as they surface. A matching label or a successful build alone doesn't establish equivalence.

## Working order

Each row is a port boundary. The linked modules are starting points. Unlisted actions are still in scope. Historical browser checks do not qualify the native build.

| Existing behavior and source | Rust entry point | Next parity check |
| --- | --- | --- |
| [Tempo](../prototype/deck-tempo.js), [tap](../prototype/deck-tap-tempo.js), [pitch slider](../prototype/tempo-slider.js) | [Tempo strip](src/view/tempo.rs) | Range, linked rate changes and Tap are available. Check controller pickup and the 30–300 BPM editor boundary. |
| [Loop pads](../prototype/loop-pads.js), [manual loops](../prototype/manual-loops.js), [hold/release](../prototype/holds.js) | [Performance](src/view/performance.rs), [loop engine](src/engine/loops.rs) | Muted roll release crossed a warp and prior loop. [Quantize](src/checks/quantize.rs) covers local and global controls and saved division. Compare physical hold ownership. |
| [Transport](../prototype/playback-intents.js), [Instant Double](../prototype/instant-double.js) | [Deck controls](src/view/decks.rs), [engine](src/engine/performance.rs) | Preserve the paired source, temporary cue ownership and channel controls. Add automatic same-file doubles. |
| [Reverse](../prototype/deck-reverse.js) | [Signed playback](src/engine/reverse.rs) and [boundary checks](src/engine/reverse/tests.rs) | Reverse reads the original PCM and releases beat Sync. Check audible transitions and controller behavior. |
| [Censor](../prototype/censor.js), [Slip](../prototype/engine.js) | [Reversed output](src/engine/slip.rs), [temporary loops](src/engine/roll.rs), [control ownership](src/view/slip.rs) | Muted checks cover whole-deck Censor, Slip Reverse and auto loops. Scratch gestures, stems and device input remain separate. |
| [Repeat](../prototype/repeat-restart.js) | [Render boundary](src/engine/repeat.rs) | Check audible seams and timing on real material. Native Repeat clears on load and avoids asynchronous restarts. |
| [Beat grid](../prototype/beatgrid.js), [Sync](../prototype/sync.js), [Smart Sync](../prototype/smart-sync.js) | [Grid](src/grid.rs), [transport](src/engine/sync.rs) | Compare paused starts, master changes and marker crossings. Keep heard alignment and pops separate from clock measurements. |
| [Key Lock](../prototype/keylock.js), [key shift](../prototype/deck-key-shift.js) | [Stereo reader](src/engine/pitch.rs), [controls](src/view/pitch.rs) | [Muted measurements](src/engine/pitch/tests.rs) cover frequency, transport, loop bounds, Censor and roll. Listen for artifacts on transients and changes of direction. |
| [Key Sync and Pitch Play](../prototype/pitchplay.js) | [Peer selection](src/studio/pitch.rs) | [Pad gestures](src/view/pitch_play.rs) and [transport](src/engine/pitch_play.rs) cover Shift selection, three ranges, release and Slip. Compare live pad timing and controller input separately. |
| [Scratch](../prototype/deck-scratch.js) | [Render](src/engine/render.rs) | Port platter motion and verify release position. |
| [Mixer curves](../prototype/mixer-curves.js), [channel filters](../prototype/channel-filter-routing.js) | [Curves](src/engine/curves.rs), [filter](src/engine/filter.rs), [mixer settings](src/view/mixer/settings.rs) | Linear and Power use the original gain laws. Rust also retains Constant power. [Four-deck gestures](src/view/mixer/tests.rs) run muted. Compare sweeps and bypass by ear. |
| [Monitor](../prototype/audio-monitor.js), [recording](../prototype/mix-recording.js) | [Mixer](src/engine/mixer.rs), [output](src/audio.rs) | Verify independent cue and recording buses with muted buffers before physical routing. |
| [Library](../prototype/library-state.js), [rows](../prototype/library-rows.js), [previews](../prototype/library-waveform-preview.js) | [Browser](src/view/browser.rs), [crates](src/library/crates.rs) | Compare selection, sorting, crate actions, preparation and preview scrubbing during a mix. |
| [Library drops](../prototype/library-drop.js) | [Scan and register](src/studio/folders.rs), [drag titles](src/view/browser/drag.rs) | Check Finder coordinates and direct external deck targeting separately. [Muted checks](src/checks/folders.rs) exercise nested drops, crate order, shutdown after scan and dragging a library title to a deck or manual crate. |
| [Export and restore](../prototype/panels.js) | [Staged JSON](src/library/backup.rs), [confirmation](src/view/browser/backup.rs), [session checks](src/checks/backup.rs) | Rust v1 recovery preserves metadata, previews and original file references. Check the Mac picker and real disconnected volumes. Legacy migration remains opt-in. |
| [Session](../prototype/deck-session.js), [storage](../prototype/session-storage.js) | [Recovery](src/studio/session.rs), [persistence](src/studio/persistence.rs) | Preserve references on interrupted loads, recovery and moved files. Keep migration opt-in. |
| [Headphone monitoring](../prototype/audio-monitor.js) | [Monitor](src/engine/monitor.rs), [routing](src/audio/output.rs) | Pre-fader trim and EQ, 10 ms gain ramps and stereo or split monitoring. Rust starts Level at 10% (unity) instead of the browser fixture’s boosted 50%. Check device channel mapping, unplug and routing on hardware. |
| [MIDI](../prototype/deck-midi.js), [performance mappings](../prototype/controller-performance.js) | [Studio actions](src/studio.rs) | Bind the same actions as the UI. Keep physical Hercules checks pending. |
| [Master mix recording](../prototype/mix-recording.js) | [Master tap](src/engine/render.rs), [bounded queue](src/recording.rs), [WAV writer](src/recording/wav.rs), [controls](src/view/record.rs) | Native captures stereo PCM24 instead of browser MediaRecorder. Check long sets, disk exhaustion and physical output loss. The [Mix source](src/recording/input.rs) adds independent trim and metering. [Writer checks](src/recording/writer/tests.rs) compare rejoined split files with an unsplit take at a reduced limit. External inputs and real 2 GB rollovers remain open. |
| [Sampler](../prototype/sampler-sync.js), [stems](../prototype/stems.js), [FX](../prototype/fx-tempo.js), [video recording](../prototype/video-recording.js) | Pending | Carry these forward after the core mix and library. Keep the old app available. |

## Instant Double comparison

The original destination button first chooses the paired deck, then the first other loaded deck. Gain, trim, EQ and routing belong to the destination. Rust shares the already decoded audio and copies transport within one mixer edit. A copied follower keeps its manual phase offset. [Muted regression](src/checks/doubles.rs) covers C to D across a loop and master tempo change with the source file removed.

The Rust destination starts muted as a deliberate safety difference. It copies the pitch reader, shift and lock without joining the source Key Sync group. Automatic same-file loading, sampler destinations and audible equivalence remain open.

## Tempo and roll comparison

[The four-deck control check](src/checks/tempo_controls.rs) uses controlled beat grids to isolate the controls. It can run with generated WAVs or four paths via `OPEN_PLAY_TEST_TRACKS`. It reads rendered fader positions, exercises Tap and a saved grid lock, and holds and resizes a roll before releasing outside and losing focus. [The engine comparison](src/engine/roll.rs) compares the advancing timeline and output samples against a parallel unrolled transport. These checks leave detector accuracy, audible seams and device behavior open.
