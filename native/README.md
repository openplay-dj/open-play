# Open Play for Rust · four-deck development preview

This is a separate development app. Its two views share four transports, the mixer and a file-reference library. The existing Electron app remains available for the functions still being ported.

## Start muted on macOS

From this directory, with a Rust toolchain and Cargo installed (built with Rust 1.93 on Apple Silicon), run the following.

```sh
cargo run --locked -- --four
```

The app starts stopped. Muted mode renders stereo samples in memory at 48 kHz without requesting an output device. Omit `--four` to start with two decks. To open a temporary session with tracks already assigned, supply local paths in order. Three or more paths select the four-deck layout.

```sh
cargo run --locked -- --temporary -- "/path/to/A.mp3" "/path/to/B.wav"
```

For a local Finder app, run `./mac-preview.sh`. It builds an ad-hoc signed development bundle beside this file. Move an older copy aside first. This is a local build, with no Developer ID distribution signature or notarization. It does not update the existing application.

Only the explicit `--audio` launch flag requests stereo output. Start with low hardware and channel levels if evaluating that path. Real output, controller and headphone routing have not been accepted. Quit and restart after output loss. No automatic failover is intended.

## Mix

1. Drop music into the window or use **Import**. Select A, B, C or D on a row. A successful load starts paused. Pause a playing deck before replacing it.
2. Click or drag the full-track preview to seek. While paused away from the cue, press **CUE** to set it. Hold at the cue for an audition, release to return, or press Space while holding to latch playback. CUE during normal playback returns paused. **Stop** rewinds that deck. **Pause all** holds positions.
3. Drag the vertical tempo slider down to speed up, or use the two step buttons for 0.1% changes. Hold the chevrons below them for a temporary nudge. Speed changes also change pitch. The large waveforms share a centered playhead and common time scale. The header zoom buttons adjust that time window.
4. Drag each EQ vertically. Double-click EQ, level, tempo or crossfader to reset. The mixer order in four-deck mode is C, A, B, D. A/C feed the left side and B/D the right. The center sends both sides at unity, so lower channel levels before layering tracks. The small meters are pre-crossfader. Output clamps at full scale.
5. Pause C and D before switching to two decks. Both stay loaded. Reopening the app restores library rows and previews only. Deck state, cue points and assignments are session-only.

## Timing, loops and preparation

- Play a deck with a grid and choose **Sync** on another deck. **Armed** waits for Play. **Synced** matches tempo and beat phase. Click again to release at the current tempo. Moving a follower’s tempo fader also releases it. Sync refuses rates beyond ±16%. Choose **Master** on a playing track to change the reference. Pause all retains the group. The first member restarted leads.
- Click BPM to shift the grid by 1 or 10 ms, move the nearest beat to the playhead, set a fixed tempo at the playhead or restore analysis. Edits affect all decks with that file. The library shows source BPM and the deck shows local playback BPM. Strong ticks group four estimated beats. Check musical downbeats by ear.
- Click **Loop** to repeat 1–32 beats. Halve or double the length, or click again to exit in place. Seek, Stop, replacement and Cue clear the loop.
- Name a **+ Crate**, select **All tracks**, then add tracks to the selected crate. Choose its name to open it. Removing members keeps library rows. Failed writes show **Retry save**.
- The master meter holds the peak before the output ceiling. If **CLIP** appears, reduce levels. Hard clipping can distort even when samples stay within range.

## Storage and limits

The fresh library at `~/Library/Application Support/Open Play Rust/library.json` contains file paths, durations, crates, BPM, grid corrections and compact previews. Temporary mode skips that file. Use **Relink** to choose a moved original. A file must decode before its replacement path commits. Existing loaded PCM remains until another load or exit. Keep your own backups. The app neither modifies original music nor imports the existing Electron profile.

One worker decodes one file at a time. Each deck can hold up to 256 MiB of stereo float PCM including overview data, roughly 12.7 minutes at 44.1 kHz. Budget up to 1 GiB for four loaded decks, another 256 MiB during replacement, up to 5 MiB of waveform cache per track and additional decoder, rendering and application overhead. Those are allocation limits, not measured resident memory. A missing source after a completed load does not remove those samples. A physical disconnect during a set still needs a live check.

This preview uses linear interpolation and three-band mixing. Key lock, saved loops, pads, effects, recording, migration and hardware controls remain in the port backlog.

## Verification

`cargo test --locked` exercises generated PCM, cue and mixer behavior, decoding, the library and output-buffer error handling. For an optional muted end-to-end check, choose four rhythmic files within ±16% of the first tempo with detectable grids and non-silent passages. The test uses the platform path separator, a temporary library and offscreen egui input.

```sh
OPEN_PLAY_TEST_TRACKS="/music/a.mp3:/music/b.mp3:/music/c.mp3:/music/d.mp3" \
  cargo test --locked local_four_deck_mix -- --ignored --nocapture
```

Four local MP3s near 128, 125, 127 and 125 BPM produced nonzero channel peaks and finite mixed samples. The offscreen check drove Play on all four decks, armed B, synced C and D, restarted the group, resized a loop, adjusted A, released a nudge, rejected hiding playing decks, paused all, returned through both layouts and retried a failed save and reopened four saved previews with the grid shift intact. Eight local estimates agreed with an earlier analyzer within 0.004 BPM. That comparison cannot establish the true beat or downbeat. This does not measure device latency, long-session dropouts, native window behavior or what a listener hears.
