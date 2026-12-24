# Your first mix in Open Play

[Download Open Play Preview 0.1.152 for Apple Silicon](https://github.com/openplay-dj/open-play/releases/tag/v0.1.152-preview.1). Check the version in the window title. See [current limitations](KNOWN_ISSUES.md) and [release notes](https://open-play-help.vercel.app/updates/).

**Coming from Serato?** Try **Settings → Layouts → Serato hybrid** for library waveform previews. In [development source after 0.1.162](acceptance/observations.md#library-after-162), plain Serato style also offers previews. Drop a folder on **CRATES** to create a crate, files on a manual crate to append them, or one file on an idle deck to load it paused. Click a column three times in a manual crate to restore saved order. The [layout observations](acceptance/observations.md) cover the development workspace. Start with two local songs. Existing Serato crates, cues and grids do not have a verified migration path.

## Prepare two songs

1. Lower your output volume. Choose **2 decks**. Open **Layout and display settings** or **Settings → Layouts** for layout, Compact/Full decks and waveform orientation.
2. Click **Import** and choose two familiar local songs with clear beats and similar tempos. Keep the originals backed up.
3. Check that both songs are in the library. If a song is missing, try importing a different file. Open **Files** and use **Retry local audio storage** for **session-only** tracks before quitting.
4. Select a row and click the left deck’s **Load**. Load the other song on the right. Wait for preparation.
5. The library’s **Preview** column shows the full song. In supported layouts, toggle **Columns → Preview waveform**. Wait for **Preparing waveform…**; use the retry button if it reports **Preview unavailable**.

## Make a manual transition

1. Turn Sync **OFF** on both decks. In Smart Sync, press **OFF** again if the deck stays in relative tempo. Reset both **TEMPO** faders to **0%**.
2. Assign the left channel to crossfader **A** and the right to **B**. Keep the master low, raise both channel faders gradually and centre the EQ knobs. If **FILTER** is visible, centre it too.
3. Move the crossfader fully left. Press **Play** on A. You should hear A alone.
4. Turn down B’s **LOW** to leave room for A’s bass. Adjust B’s **TEMPO** until the displayed BPM is close to A’s. Start B on a beat, then ease the crossfader towards the centre **until you hear both songs**.
5. Click B’s track title to leave the tempo control. If B’s beats arrive early, briefly hold **G** to slow B down. If they arrive late, use **H** to speed B up. Release to return to the tempo you set.
6. Listen for a steady beat over several bars. If the songs drift apart, adjust B’s **TEMPO**. Once they stay together, lower A’s **LOW** as you bring B’s **LOW** back to centre. Finish the fade to B and pause A.

## Use Sync deliberately

For another transition, keep the playing deck as **MASTER** and press **Sync** on the incoming deck.

- **Simple Sync** matches tempo only on a paused deck. Start it on a beat. With both decks playing, Sync attempts to align beats or transients. Adjust with jog if needed.
- **Smart Sync** can arm an aligned launch on a valid beatgrid. Look for **SYNC ARMED** before pressing **Play**. An inaccurate grid can still leave the music out of time.

The white **NOW** line marks playback. Short ticks are beats; long numbered ticks are bars. Different bar numbers can be normal. Listen as well as watching.

Preserve an actual pop, click or stall once; avoid repeated clean Sync attempts. See [reporting](KNOWN_ISSUES.md#report-a-problem).

## Temporary Cue and headphone CUE

While paused, press deck **CUE** to set the current position. Hold to audition; release to return paused. Hold CUE and press Play to continue after release.

Mixer **headphone CUE** selects a monitor channel, separately from deck Cue. Computer stereo provides no independent headphone output. Physical routing/controller acceptance is [pending](KNOWN_ISSUES.md#devices-and-advanced-modes).

## Save your work and stop

- Open **Performance panels (…) → Library tools → Export prototype backup**. This saves crate/settings/track metadata, including cues/grids. It contains **no audio or recordings** and is not a complete session snapshot.
- Before **Restore backup**, pause all decks/samples and export the current metadata. Restore updates matching entries; import unmatched audio separately. A session-only result will not survive restart.
- In **Recording**, select **Master mix**, then **Start recording**. **Stop recording** and **Download capture** before quitting. Mic/Aux choices are simulated; actual capture is the master mix.
- Pause all decks, including hidden C/D decks, and stop Sampler playback. Confirm stopped timers and a silent master meter. A lowered fader does not stop playback.
- Quit normally and reopen the app. Check that both saved songs are in the library and playback is paused.

## Essential keyboard controls

These current Help bindings are ignored in inputs or open dialogs. If **Playback Keys Use Shift** is enabled, hold Shift or use Caps Lock for playback keys.

| Action | Left deck | Right deck |
|---|---|---|
| Load the selected track | Shift + ← | Shift + → |
| Play / pause | W | S |
| Temporary Cue | I | K |
| Hold jog slower / faster | T / Y | G / H |

**Command + F** focuses search. See **Help** for other implemented bindings; full shortcut parity remains unfinished.
