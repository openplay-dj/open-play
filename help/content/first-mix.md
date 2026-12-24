![Deck A and B transport, tempo faders, channel EQ and bottom crossfader](/assets/screenshots/workspace-two-decks.jpg "Two-deck Compact view. Locate each deck’s Play, CUE and TEMPO controls, then the mixer and crossfader between them.")

## Prepare two songs

1. Lower the computer volume and open **Open Play Preview**. On an Apple Silicon Mac, follow the [installation guide](/installation/) if you need the app.
2. Choose **2 decks**. For a familiar starting point, use **Settings → Layouts → rekordbox style**, Horizontal waveforms and Compact decks.
3. Click **Import** and choose two familiar local songs with clear beats and similar tempos. Keep the originals backed up.
4. Check that both songs appear in the library. If a song is missing, try importing a different file. Open **Files** and use **Retry local audio storage** for **session-only** tracks before quitting.
5. Select a library row and click the left deck’s **Load**. Select the other song and load the right deck. Wait for audio preparation.
6. The library **Preview** column is a full-song waveform. [Previews have their own preparation and retry states](/library/#waveform-previews).

## Make a manual transition

1. Turn Sync **OFF** on both decks. In Smart Sync, press **OFF** again if the deck stays in relative tempo. Reset both **TEMPO** faders to **0%**.
2. Assign the left channel to crossfader **A** and the right to **B**. Keep the master low, raise both channel faders gradually and centre the EQ knobs. If **FILTER** is visible, centre it too.
3. Move the crossfader fully left. Press **Play** on A. You should hear A alone.
4. Turn down B’s **LOW** to leave room for A’s bass. Adjust B’s **TEMPO** until the displayed BPM is close to A’s. Start B on a beat, then ease the crossfader towards the centre **until you hear both songs**.
5. Click B’s track title to leave the tempo control. If B’s beats arrive early, briefly hold **G** to slow B down. If they arrive late, use **H** to speed B up. Release to return to the tempo you set.
6. Listen for a steady beat over several bars. If the songs drift apart, adjust B’s **TEMPO**. Once they stay together, lower A’s **LOW** as you bring B’s **LOW** back to centre. Finish the fade to B and pause A.

Laptop speakers let you hear both songs through the master. Auditioning the incoming song privately needs a [separate headphone output](/mixer/#headphone-cue).

## Try Sync

For another transition, keep the playing deck as **MASTER**. Press **Sync** on the incoming deck. With [Simple Sync](/sync/), a paused deck matches tempo only. Start it on a beat. With both decks playing, Simple Sync attempts to align the beats. **Smart Sync** can arm an aligned launch on a valid beatgrid. Look for **SYNC ARMED** before pressing **Play**.

The white **NOW** line marks playback. Long numbered marks are bars, short marks are beats. Different bar numbers can be normal. If it sounds off, use your ears and inspect the grid instead of repeatedly pressing Sync.

## Finish the session

- Pause all decks, including hidden C/D decks, and stop any Sampler slots. Check stopped timers and a silent master meter.
- If you recorded, **Stop recording → Download capture** before quitting.
- Export a [metadata backup](/backup/) and retain the original songs. A metadata backup contains no music or recordings.

After quitting normally, reopen the app and check that both saved songs are in the library and playback is paused.

For play/pause, jog and Cue keys, see [Keyboard shortcuts](/keyboard/). For pops or stalls, preserve one actual failure and follow [Troubleshooting](/troubleshooting/).
