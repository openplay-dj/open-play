# Open Play for Rust · four-deck development preview

This is a separate development app. Its two views share four transports, the mixer and a file-reference library. The existing Electron app remains available for the functions still being ported.

See the [original-to-Rust port checklist](PORT.md) for behavior comparisons and remaining gaps.

## Start muted on macOS

From this directory, with a Rust toolchain and Cargo installed (built with Rust 1.93 on Apple Silicon), run the following.

```sh
cargo run --locked -- --four
```

The app starts stopped. One preview at a time can open the saved library. For a second independent session, use `--temporary`. The empty `library.json.lock` file can stay in the library folder after you quit. Muted mode renders stereo samples in memory at 48 kHz without requesting an output device. Omit `--four` to start with two decks. To open a temporary session with tracks already assigned, supply local paths in order. Three or more paths select the four-deck layout.

```sh
cargo run --locked -- --temporary -- "/path/to/A.mp3" "/path/to/B.wav"
```

For a local Finder app, run `./mac-preview.sh`. It builds an optimized, ad-hoc signed development bundle beside this file. Move an older copy aside first. This is a local build, with no Developer ID distribution signature or notarization. It does not update the existing application.

Only `--audio` enables sound. With that flag alone, the master uses outputs 1–2 and defaults to stereo. Real output, controller and headphone routing still need live checks. Quit and restart after output loss. There is no automatic failover.

### Headphones

Select the headphone **Cue** button in a mixer channel to monitor it after trim, EQ and any active channel filter, even with its fader closed or the channel muted. The deck **CUE** button still controls playback. Click the headphone icon beside the crossfader to set **Mix** from selected decks to master and adjust **Level**. Level starts at unity (10%). Higher settings boost the signal up to 12 dB. **Split** puts selected decks in the left ear and master in the right. **Master only** overrides Split and Mix.

For a mono sound system, click a mixer letter and turn on **Mono output**. Both speakers receive the average of left and right. The master feed in headphones follows the speaker mix. Independent channel cues, the master meter and recordings keep their stereo signal. Disable Mono output to return to stereo. The setting is saved.

Independent monitoring requires an explicit `--audio --cue-output` launch and a four-channel floating-point output configuration at the device’s current sample rate. It uses master 1–2 and headphones 3–4. Check the device’s channel assignments and start with hardware levels down. A stereo-only device cannot use that configuration. The app never folds headphone audio into master. Without `--audio`, both outputs stay silent.

### MIDI controls

**Library ▾ → MIDI controls…** lets you select one input per session. Choose a mapping, click **Scan MIDI inputs**, then **Connect** beside the device. Open Play starts disconnected. The preview sends no MIDI output. The default **Tempo and Sync only** mapping ignores Play and Cue.

- **Hercules Inpulse 300 MK2** uses the original A/B pitch mapping (inverted 14-bit CC 8 and 40 on channels 2 and 3). The shifted channels 5 and 6 move the physical baseline without changing speed. Note 5 engages Sync on the normal channels and releases it on the shifted channels. Physical operation still needs checking.
- **Tempo and deck controls** adds Hercules A/B Play, temporary Cue, headphone Cue, Slip, Quantize, four-beat loop and Loop In/Out. Shift adds previous track, stutter, tap tempo, tempo range and loop half/double. Tap tempo can edit an unlocked grid. Stutter can start a paused track. Hold temporary Cue to audition, release to return or press Play while holding to continue.
- **Decks, mixer and library** adds the crossfader and A/B channel level, EQ, trim and filter. Move each control through its displayed position to take over, including after a mouse adjustment or reconnect. Filter controls require Channel Filters to be enabled. The trim knob covers −12 to about +6 dB. If the software trim is higher, bring it down to +6 dB or less first.
- The same mapping accepts A/B performance pads on MIDI channels 7 and 8. Hold a saved Hot Cue to audition from pause, press Play to keep it running, or use Shift + Hot Cue to **clear** the mark. Shift + Pitch Play selects or sets a cue. Pitch Play follows the range in the deck panel.
- Auto Loop and Roll follow the deck’s Roll range. Pads 1–4 start at ⅛, ¼, ½ and 1 beat by default. Pads 5–8 jump back, halve the jump, double it and jump forward. Enable **Use all eight Auto Loop and Roll pads** in MIDI controls to use the whole row for loop lengths. Hold Roll to repeat over a running clock.
- Manual Loop pads 1–7 control In, Out, toggle, reloop, previous slot, next slot and Save. The controller and Performance panel share the selected slot. Save **replaces that slot**. During forward playback, Toggle and switching saved loops keep your current position until Out. If you have reached or passed Out they return to In. During a loop, press the In or Out button or manual pad and turn the jog to adjust that boundary in 1 ms steps. Press the same edge again or save the loop to end the edit. The physical mapping still needs a controller check.
- In **Decks, mixer and library**, turn the rim to nudge a playing track or move a paused track by 10 ms per tick. Nudge returns to normal after 150 ms without motion. Touch the top to scratch. Shift + touch moves four times as far. Switch **Vinyl** off for A or B in MIDI controls or press Shift + Slip to bend a playing deck with the top. Paused touch still scratches. The platter uses your 33 or 45 RPM setting. The assumed 248 ticks per revolution still needs hardware calibration.
- With that mapping, turn Browse to move through visible tracks. Shift moves ten rows per step. Press Browse to switch between crates and tracks. After All tracks, favorites appear once, including favorites inside folded branches. Search stays active. Prepare adds the selected track, Shift + Prepare opens the queue, and Load puts the selected visible track on paused A or B. Release Cue or scratch and finish editing before loading. Press Play separately after the load finishes.
- **Pitch bend** maps channels 1–4 to visible decks A–D. To take control, move the hardware fader through the current tempo. The selected ±8%, ±16% or ±50% range sets the travel even when the screen expands to show a wider rate.
- While linked, movements change group tempo. If an unrelated deck takes Master, move the hardware fader through the displayed speed to pick it up again. If Sync took the speed outside the physical range, first bring it within reach using the on-screen controls. Release Sync once to keep speed and enter **REL**. The fader then moves only that deck. Click **REL** to sync again. To revert to the absolute hardware position, use **Restore physical pitch** in the MIDI window or send a second Sync Off. This can change speed immediately. If no position is known, the first packet takes over. A manual replacement from REL loads paused at the known physical pitch.
- **Disconnect** clears the input and pickup state without moving the faders. The preview drops the connection on queue overflow or more than 500 ms of input delay. When the selected input disappears, the preview ends temporary MIDI auditions and leaves normal playback alone. It checks every 200 ms while the UI runs. A quick unplug and replug can go undetected. Scan and connect again to resume control.

### Record a mix

Open **REC** and choose a source before starting a take. **Master** is the default and includes the master level, headroom and stereo limiter. **Mix · pre-master** follows the EQ, filters, channel faders, mutes and crossfader before those three stages. Both exclude headphone-only audio. To change the source, finish the current take first.

Choose **Start recording**. Use **Rec gain** to set recording level independently of the speakers. Watch the peak meter and lower the gain if it shows **CLIP**. Double-click the slider to reset. For a clipped Master signal, lower the upstream level too. **Pause all** continues recording silence. **Stop recording** finishes the take. Open **Saved** to see its location. Muted preview can record with physical output off.

Each take goes to a new stereo 24-bit WAV in `~/Music/Open Play/Recordings`. At 48 kHz a minute takes about 17 MB. Files split at 2 GB (about 1 h 56 min at 48 kHz), continuing with ` - 002.wav`, ` - 003.wav` and so on. The recorder stops at a filename collision. **Check file** shows interruptions and the location of finalized audio. Header checkpoints every second can leave interrupted recordings readable. An abrupt shutdown can still lose audio.

## Mix

1. Drop music into the window or use **Import**. Drag its title onto a paused deck or select A, B, C or D on a row. A successful load starts paused. Pause a playing deck before replacing it. During loading, that deck’s track controls wait for the replacement. Stop can cancel a replacement and rewind. A press begun on the old track cannot start the new one.
2. Click or drag the full-track preview to seek. When it has focus, ← and → move one second, and Home and End go to the start and end. To prevent accidental jumps, enable **Library ▾ → Protect playing decks from seeks**. Hold Shift to override protection. Shift+←/→ seeks on the focused overview and loads A/B when the library has focus. While paused away from the cue, press **CUE** to set it. Hold the button to audition and release to return. With **CUE** focused, hold Space or Enter to audition. Click Play during the hold to keep playing. For a mouse hold, Space also keeps playback going. CUE during normal playback returns paused. **Stop** rewinds that deck. **Pause all** holds positions.
3. Drag the vertical tempo slider down to speed up, or use the two step buttons for 0.1% changes. Click the tempo circle to cycle ±8%, ±16% and ±50% without changing speed. The fader scale expands to fit a larger synced change. Command-click the slider to reset. Hold the chevrons below the step buttons for a temporary nudge. With keyboard focus outside editors and controls, use T/Y for A or G/H for B to slow down or speed up while held. Speed changes also change pitch. The large waveforms share a centered **NOW** line and a common time scale. Use the waveform icon next to **4 decks** to switch between stacked horizontal lanes and side-by-side vertical lanes. Upcoming beats appear on the right or below the line. The header buttons or +/= and −/_ adjust the window from 1 to 16 seconds. The numbers count bars within each song, so the numbers can differ when beats align. **Grid phase** places each readout beside or below its lane. The direction is saved with the library. Deck and library previews always stay horizontal.

   **Scratch** by dragging around the edge of the tempo circle. Click it to change range. Right-click for 33 or 45 RPM (shared by all decks and saved with your library, 45 by default). On a large waveform drag left or up to advance and right or down to rewind, following the lane direction. Hold Shift when starting a waveform drag for finer movement. When the waveform has focus, hold ← or → to move backward or forward. Vertical lanes also accept ↑ and ↓. Space or Enter holds the track still. Release or press Escape to let go. A normal scratch keeps the new position. With Slip enabled, playback continues underneath and returns there. A paused track stays paused after release.

4. Drag each EQ vertically. Double-click EQ, level, tempo or crossfader to reset. The mixer order in four-deck mode is C, A, B, D. A/C feed the left side and B/D the right. The default linear setting sends both sides at unity in the center. Click a mixer letter to adjust trim (±12 dB), choose Left, Right or Thru and adjust the shared crossfader and channel fader curves. Linear and Power have an adjustable amount. Constant power uses a fixed curve. Reverse swaps sides. Bypass sends both sides at unity. Turn on **Channel filters** in the same menu for a filter below each EQ. Drag down for low-pass or up for high-pass. Double-click to center. Turning filters off hides and bypasses them while retaining the dial positions until quit. Thru bypasses the crossfader. Mute silences the channel on the master while its meter and playback continue. Lower levels before layering tracks. The small meters are pre-crossfader. Output clamps at full scale.
5. Pause C and D before switching to two decks. Both stay loaded. Reopen the app and click **Restore decks** to return to the saved two- or four-deck layout with all tracks paused at their saved positions. Hidden C and D return paused too. Earlier Rust previews may reject the vertical waveform preference, new smart crates, metadata, the saved layout, seek protection, crate favorites, color tags, comments, track levels or grid undo history. Keep a backup before switching versions. The app starts with empty decks. The first settled load, periodic checks around every 30 seconds and clean exit can save changed positions. Periodic saves of deck positions wait for loads and held Cue to finish. On clean exit, a pending replacement keeps the installed track and a Cue audition returns to its mark. Empty starts and temporary sessions leave the saved set alone. Once loads settle, an offline deck keeps its saved track and position while the other decks continue to save. User edits and settled deck assignments can save during background analysis. Preview-only updates are batched. A failed or interrupted save can leave an older position on disk. Explicitly unloading a deck removes its saved assignment, even for the last deck. Crossfader assignments, curves, reverse, bypass and filter visibility persist. Live levels, knob positions, temporary cue, tempo, Sync and the active loop are session-only. Saved loop slots persist.

Click a deck letter to access **Hot cues**, **Beat jump** and **Unload**. Press an empty pad to set a cue. Shift-click to clear it. While paused, hold a saved pad to preview it and release to return to the mark. Press Space during a mouse hold to continue, or right-click and choose **Play from cue** for direct playback. While playing, a pad jumps to its saved time and releases Sync on that deck. With Slip enabled, holding the pad temporarily plays the cue over the advancing timeline and releasing returns to that timeline. A beat jump retains fractional beat phase. Pause before unloading.

Right-click a saved pad and choose **Edit cue…** or **Edit loop…** to change its name or color. For cues you can also enter the exact time in seconds. Use **Swap with** to move a mark and its label together. **Chronological pads** shows cues and loops in time order. Turn it off to return to your manual layout and enable swaps.

**Library ▾ → Play from First Cue Point** starts a normal load paused at the first saved cue in the displayed order. It defaults to off. Session recovery keeps the saved deck position.

**Match levels across tracks**

Open **Master ▾** for separate volume and output level controls. The header fader adjusts volume. The output slider spans −12 to +12 dB. Cmd/Ctrl-click sets 0 dB and Option/Alt-click sets +3 dB. Enable **Reserve 3 dB** to leave extra room before limiting. It starts off. All three settings are saved. Restoring an older backup keeps any master value that the backup omits.
The meter holds peaks for 600 ms. **CLIP** warns that the mix exceeds full scale before the reserve. **LIMIT** shows how much the limiter turned down both channels together. Hover to see the output peak. Lower Master or the loudest channel if warnings persist.

Click a mixer letter and select **EQ boost**. **+6 dB** is the default. Choose **+12 dB** for more boost. A knob halfway above neutral goes from +3 to +6 dB. Neutral and cuts down to −24 dB stay where they are. This affects all four channels, including hidden C and D. The choice is saved. Watch the master meter when boosting.

Click a loaded mixer letter to set **Track gain** (±24 dB). With that slider focused, use the arrows for 0.1 dB steps or Shift+arrows for 0.01 dB. Cmd/Ctrl-click the slider for 0 dB. Option/Alt-click restores the measured level when Auto Gain is on. This follows the file on every deck. **Trim** stays with its channel. At the default 80% channel and 70% Master, a single track plays about 5 dB below its source with the linear crossfader centered.

**Auto Gain · all decks** starts off. Switching it on changes loaded decks together. Reference 92 targets −15 LUFS. Automatic boosts leave 1 dB of space below full scale where the measured sample peak allows it. This does not limit true peaks, EQ boosts, manual changes or summed tracks. Watch Master when layering. **Reset Auto** clears your adjustment to the measured gain. Turn Auto Gain off to return to the saved manual value.

With the workspace focused, use these keys on A and B. Close menus and leave the search field first.

| Action | A | B |
| --- | --- | --- |
| Play or pause | W | S |
| Hold temporary Cue | I | K |
| Hot cues A–E | 1–5 | 6–0 |
| Key Lock | F5 | F10 |
| Toggle Reverse | Q | A |
| Hold Censor | U | J |
| Nudge slower or faster | T / Y | G / H |

Hold a number to preview a saved cue on a paused deck. Tap the same deck’s Play key during the hold to keep playing. An empty slot sets a cue. To clear a cue, use **Cmd+Shift+number** or **Ctrl+Shift+number**. With **Library ▾ → Playback Keys Use Shift** enabled, hold Shift for the shortcuts in this table and for Loop In and Out. Shift alone never deletes a cue from the keyboard.

While holding **I** or **K**, press the same deck’s Play key to continue after release. For example, hold **K** and tap **S** to keep B playing. Use **O** and **P** for Loop In and Out on A. Inside a loop these keys select the edge to trim with the jog wheel. Releasing a key or leaving the window ends a temporary hold.

To undo a load, pause the deck and choose **Previous** from its deck letter menu. After unloading, **Previous** appears on the empty deck. Or click the deck title and press **Cmd+Z** or **Ctrl+Z** with menus closed and search unfocused. A short white line marks the selected deck. The previous track returns paused at its last position. If the file is missing, reconnect it and try again. Each deck remembers one previous assignment for this session, without storing another copy of the music.

### Scratch Banks

Select a track in the library. On an empty deck click **Scratch Banks**, or click a loaded deck’s letter and choose **Scratch Banks**. Choose bank A–D and click **Assign** in one of eight slots. You can also drag a library title onto a slot. The banks are shared across decks. **Clear** removes the track from that slot and keeps its settings.

Choose **Start** or a numbered hot cue, then set **Repeat** and **Key lock**. Cue numbers use the stored pad order. A missing cue starts at zero. **Load** brings the track into the addressed deck paused, even with Instant Doubles or first-cue loading enabled. Pause a playing deck before replacing its track. Shift-click **Load** on an assigned slot or click **Previous** to return to the previous track at its saved position during this session.

Assignments and slot settings travel with the library and its backups. Relinking the library track updates its slots. No music is copied. Older Rust previews may reject a library with saved banks. The **Decks, mixer and library** mapping accepts Scratch Bank and shifted return pad messages on A/B. The physical mapping still needs a controller check.

### Loading and Sync

By default, replacing a track releases Sync. Enable **Library ▾ → Maintain Sync on track load** to keep a linked deck in the group when the new grid and tempo are usable. Manual replacements wait for **Play**. Autoplay joins the next song to the running group automatically. Restored sessions and Instant Doubles stay independent. Press **Stop** to cancel a pending replacement. An empty deck shows **Cancel load** during a request.

For an **Instant double**, choose **Double** on the empty destination or click a paused deck letter and choose **Double** to replace it. The button names the source, preferring the paired deck (A/B or C/D) then the first other loaded deck. The copy shares the decoded audio and starts at the same position, cue and tempo. It copies an active loop or an unfinished **In** marker. Press **Out** on the copy to finish a separate loop. A copy of the master follows it. A copied follower keeps its phase adjustment. The copy takes the source track gain. The destination retains its channel fader, trim, EQ and routing and starts muted even when playing. Unmute to bring it in. Finish nudging or auditioning first. Decks awaiting restore are reserved.

**Library ▾ → Instant Doubles** is off by default. Turn it on to copy the same track when you load it with a library button or drag its title to another deck. A matching paired deck wins, then the first matching deck in the current layout. The destination starts muted. Startup, external imports and session recovery keep their own positions.

The library reads title, artist and album where available. Search by tag, filename, comment or estimated musical key. Add `type:flac` to match a filename extension exactly, ignoring case. This checks the extension. Combine filters, for example `type:flac genre:house year:1997 added:2026-10`. Genre matches part of the current genre tag, including local edits. Year matches a four-digit track year. Added matches the local import date by year, month or day (`YYYY`, `YYYY-MM` or `YYYY-MM-DD`). Click a column heading to sort, click again to reverse, then once more to return to the original order. The key estimate can be blank on weak material. Earlier imports get these fields the next time they load.

Right-click a library title and choose **Track details…** to edit title, artist and album together. **Save** stores your values in Open Play and applies them to the deck titles, search, sorting and history export. Set **Rating** from 1/5 to 5/5 or choose **Unrated** to clear it. Use **Comment** for a searchable note of up to 512 characters. **Reset to embedded** previews the original fields and keeps your note. To remove the note, choose **Clear comment** and save. Choose **Save** to keep them or **Cancel** to discard changes. Open Play leaves the source file untouched.

For embedded JPEG or PNG artwork, the library and backup keep a 40 × 40 thumbnail (about 6.4 KB per pictured track in JSON). The browser and deck headers show it when there’s room. The full title menu and waveform remain available on narrower screens. Older rows gain art when loaded again. Missing, damaged or oversized pictures may be skipped. No online lookup is made. Keep an export from your earlier Rust preview if you intend to roll back. Older previews can reject libraries with new tag or column fields.

Click a library waveform, title or metadata cell to select the track. Sorting keeps the selection in view. Double-click the same spot to load it onto the focused paused deck. The highlighted deck letter shows the destination. You can also drag a waveform to a paused deck or use the A–D buttons. Library waveform clicks do not seek the playing track.

**Build preview** prepares just that row, even with other imports paused. If a file is unavailable, reconnect its drive and click **Retry** beside its cached waveform or in the empty preview space. If the file moved, choose **Relink**. A preview retry checks the file without loading it onto a deck. During a normal import, visible previews get priority after deck requests and individual retries.

Open **Library ▾ → Columns…** to show or reorder BPM, key, length, artist, album, play count, file type, rating, comment, genre, year and date added. When the columns no longer fit, use **1/2 ›** and **‹ 2/2** beside Track to switch pages. The current sort stays in effect across both pages. All tracks and smart crates share a sort that survives reopening. Moving an open manual crate keeps its temporary column sort. Reopening the crate restores its saved track order. Empty comments and unrated tracks sort last in either direction. Use **Left** and **Right** to move a field. Clear **Preview waveform** to give the track title more space. Hiding previews keeps the cached waveforms. **Restore defaults** brings back the waveform, BPM, key and length. Back up before switching builds. Older Rust previews may reject a library saved with a sort or hidden previews. Your choices apply to crates, Prepare and History and are saved with the library. Hiding the active sort field clears that sort.

## Timing, loops and preparation

New imports use the original Open Play bass attack detector with native timing adjustments across the track. Previously imported tracks keep their earlier analysis method, including after relinking. That keeps shifts and locked edits in place. Restoring analysis uses the method saved with that track. Back up your library before switching builds. Earlier Rust previews may reject the new fields.

- By default, Sync matches the nearest grid beat. To line up the heavy grid lines, set beat one correctly on both tracks and enable **Library ▾ → Align Sync to bars**. On the next Sync or armed launch, the incoming deck seeks to the nearest matching point in a four-beat bar. This can skip part of a track. The setting itself leaves playing tracks in place. If either deck has a one- or two-beat loop, only tempo follows. Exit the loop and Shift-click Sync to realign. The millisecond display still measures the nearest beat. Use the four dots to compare bar positions.
- Play a deck with a grid and choose **Sync** on another deck. If no master is selected, the earliest still-playing eligible deck leads. **Armed** waits for Play. **Synced** indicates matching grid phase. **Tempo** means speed is linked but the selected beat or bar alignment is off or unavailable. A live seek keeps the position you chose. Shift-click **Tempo** to realign, or pause and press Play. Seeking the master leaves the other playheads in place. Click again to release at the current tempo. Moving a linked fader changes the tempo of the Sync group. Release Sync first to adjust just that deck. A change that would put any linked deck outside 0.25×–4× is refused. Choose **Master** on a playing group member to move the reference. The previous master follows new tempo changes. Choosing an unrelated track as master releases the old group at its current speed. Pause all retains the group. The first member restarted leads. Starting a separate Sync pair releases the paused pair at its existing speeds.
- A master **Beat jump** across a tempo marker keeps the group's BPM. If the required speed is outside the transport range, the jump is refused. Sync before a quantized loop IN preserves the lead-in.
- Click BPM and press **Tap BPM** on successive beats. The grid uses source BPM corrected for current playback speed. Changing speed starts a fresh tap sequence. The grid editor accepts 30–300 BPM. **Lock beat grid** protects grid edits across restarts while cues remain editable.
- Click BPM to shift the grid by 1 or 10 ms, move the nearest beat to the playhead, set a fixed tempo at the playhead or restore analysis. Edits affect all decks with that file. Use **New BPM** and **Add warp marker** to change tempo from the nearest beat. Manual markers replace the analyzed tempo changes from the first marker onward. Edit or remove a marker, clear all markers or undo the last change on that track. A persistent library keeps one previous grid per track, even after restart. If a change puts Sync outside its range, **Off !** appears on the affected deck. Hover for the reason. The library shows base source BPM and the deck shows local playback BPM. Strong ticks group four estimated beats. Check musical downbeats by ear.
- Open a deck’s BPM. If the detector picked double or half tempo, adjust **Min** and **Max** within 30–300 BPM, then choose **Reanalyze beats**. **Reset range** returns to 70–190 BPM. The range is for this session and leaves import settings unchanged. The preview shows the beat shift near the playhead when a grid exists. Review the new tempo and markers before choosing **Save grid**. **Discard** keeps the old grid. You can try this on a relinked track without changing the original music file.
- Open a deck’s BPM and choose **Check drift**. The check runs on the buffered track. It reports the early attack offset separately from sustained timing changes. Positive offsets mean measured attacks arrive after grid lines. Low coverage or disagreement can leave you with no suggestion. The check estimates pulse timing only. Verify the musical beat by ear.
- If offered, choose **Stage correction** to review proposed source tempos and marker times. **Save grid** replaces the tempo, shift and markers for every copy of that track. Close the window or choose **Discard** to leave the draft unapplied. **Undo last edit** returns to the previous grid. **Lock beat grid** prevents changes.
- After loading music, toggle **Grid phase** in the header. Choose a playing **Master**. Each playing lane shows its difference in BPM and the nearest beat offset in milliseconds at the master tempo. The four dots count from each track’s grid origin. Zero means the estimated beats coincide. The actual kicks and musical downbeats can still differ. Missing and weak grids get a status instead of an offset.
- Open a deck letter and hold a **Roll** pad with the pointer, Space or Enter. Drag to another pad to change length. A late press keeps the elapsed fraction of the repeat. In reverse the repeat ends at the snapped beat. The range buttons reach 1/32–128 beats. Release to return to the advancing timeline, including any earlier active loop.
- Choose **Slicer** beside Roll. **Domain** divides 2–64 beats into eight pads. **Quantize** sets how much of each slice repeats. Hold a pad to audition, drag across pads to change slices and release to return to the underlying track or to pause. On a focused pad, hold Space or Enter. Shift also works. The last pad you press takes over. Releasing it ends the audition even if the previous key is still down.
- **Slicer Loop** keeps the eight pads on the same section until you turn it off. A section clipped to a partial beat at a file edge is unavailable on a Sync master or follower. Move inward or choose a shorter domain.
- In **Performance**, toggle **Reverse**. From zero, Play starts at the last sample. Switching mid-track keeps the playhead and rate, releases beat Sync on that deck and leaves the other decks moving forward. Release Cue or Roll before switching direction. An instant double copies direction and Repeat. Loading another file clears both.
- Turn on **Slip** before starting Reverse or an automatic loop on a playing deck. The timeline keeps advancing underneath. Exit the effect or switch Slip off to return to that position. **SLIP** in the lane indicates this temporary playback. Manual loops still use their saved endpoints.
- Hold **Censor** on a forward-playing deck to play backward temporarily, even with Slip off. Release to rejoin the track. The button supports pointer, Space and Enter. Escape or focus loss ends the hold. **CNS** marks this state. At the start of the source it goes silent until release.
- **Repeat** in a deck’s Performance panel wraps at the end without scheduling a new Play action. A loop takes priority. Temporary Cue returns to its mark. During active Beat Sync, playback resumes at the first matching beat phase, which can skip part of the first beat. Loading a track clears Repeat.
- **Q** toggles Quantize across all decks. **Q·** means only some decks have it on. Click a deck letter to set Quantize independently and choose the shared beat division (one beat through 1/16). The division is saved. Snap applies to new cues, auto loops and manual In/Out. Turn Q off for exact positions. Existing saved marks and loop adjustments stay exact.
- Click **Loop** to repeat 1–32 beats. With a pad loop active, the same controls show and resize it from 1/32 to 128 beats. Halve or double the length, or click again to exit in place. Seek, Stop, replacement and Cue clear the loop.
- Click a deck letter, then choose **In** and **Out** at two positions. If Out snaps ahead of the playhead, playback continues up to that boundary. While paused, setting Out leaves the playhead in place. Choose **Reloop** to return to In during a manual loop or after exiting it. Adjust either end in 10 ms steps, or hold Shift for 1 ms. Click an empty slot (L1–L8) to store the current loop or the last loop after Exit. Click an occupied slot to recall it. **Save L1** replaces the displayed slot’s times and keeps its name and color. The number follows the selected loop if chronological order changes. Shift-click a slot to clear it. Recall preserves paused or playing state. Manual loops and exact recall release Sync on the deck.
- **Folder** scans subfolders in the background and creates a crate in numeric filename order. Hidden entries and nested links are skipped. Matching folder names get a suffix. Wait for the crate to appear before quitting. A scan still running at quit is discarded.
- When the system supplies a drop position, drop files on a manual crate in the chooser to add them without switching crates. Dropping on the track list adds them to the open manual crate. Drop one song on an idle deck to load it paused, even with Instant Doubles enabled. If the Mac sends only a file path, choose **→ A**, **→ B**, **→ C** or **→ D** beside the song title in the status bar. **Dismiss** leaves the song in the library. Multiple files, folders and playlists import without loading a deck.
- Name a **+ Crate**, select **All tracks**, then add tracks to the selected crate with **Add** or by dragging their titles onto its name. Dropping an existing member keeps its place. Choose its name to open it. Use the arrow beside the crate name to **Find crates**. Enter opens a unique match. Opening a crate or choosing **All tracks** clears track search. Manual crates reopen in saved order. Right-click a title and choose a containing crate to jump to the song while keeping your search. **Show in crate** includes parents that display the song through a subcrate.
- To keep the current set open, right-click a song title and choose **Add to crate…**. Search for a manual crate and click its name. You can also drag a title over the crate arrow, then release on a destination. Each crate keeps its own order. Crates that already contain the track directly are disabled. Smart crates use their rules.
- In a crate with two or more tracks, **Order** opens the full saved list. Drag a title to its new position or use **Up** and **Down**. A search or column sort changes only the displayed list. Removing members keeps library rows. Failed writes show **Retry save**.
- Choose **Custom**, **A–Z** or **Newest** in the crate menu to order siblings under each parent. Favorites stay pinned. Newest uses the creation day, keeps manual order for ties and puts undated crates last. Switch back to Custom to use **Move up** and **Move down**. The browser remembers the choice and preserves track order.
- To nest a crate, open the arrow menu and drag the crate onto its new parent. Drag it to **Drop here for top level** to move it back out. You can also choose **Parent…** and select the destination. Use **+** and **−** to expand or fold the list. Searching finds crates inside folded branches. **Include subcrate tracks** shows direct members first, then tracks from child crates in order, skipping duplicates. Turn it off to see direct members only. **Add**, **Remove** and **Order** edit direct membership. Moving a crate swaps it with a sibling. Removing it moves its children up a level.
- Open the arrow beside the selected crate and check **Favorite** for a shortcut at the top. Uncheck to remove the shortcut. Both entries use the same tracks, saved order and color tag. Choose **A**, **B**, **C** or **D** to match a deck color, or **Custom…** and **Apply color** for your own. **Clear** removes the tag. Use the same menu to **Move up**, **Move down** or **Remove…**. Clear the crate search to see those actions. Reordering and removal wait for file registration so dropped files reach the right crate. Removal asks for confirmation, leaves the songs in All tracks and on disk, and keeps loaded decks playing. Removing the open crate turns Autoplay off.

### Smart crates

Open **Library ▾ → New smart crate…**. Name the crate, choose a field, comparison and value, then select **Create crate**. The first rule starts at 124 BPM or higher. Choose **Add rule** to combine conditions. **All rules** requires every condition. **Any rule** accepts one or more matches. Use **is** with an empty value to find a missing field. Missing BPMs never qualify for numeric comparisons.

- Leave **Live update** on to follow imports, play counts and edits. Turn it off to freeze the matches. Choose **Rules → Refresh membership** to save changes and take a new snapshot. Rules always check the whole library. Search only narrows what you see.
- To add a file, import into **All tracks**. A smart crate owns rules, so it has no manual Add, Remove or Order buttons. Smart subcrates contribute no results to a parent. Smart crates share the library sort. A manual crate opens in its saved order.
- Right-click a title and open **Track details → More tags** to see embedded genre, year, label, grouping, composer and remixer when available. Set **Library genre** to fill a gap or override a genre in search and rules. Clear it to use the embedded value again. Rating Emoji and Whitelabel are library notes. Older rows gain embedded tags on the next decode. Added dates start with new registrations and use the local calendar. Use YYYY-MM-DD in date rules.

### Analyze tracks

Click a track title, then choose **Library ▾ → Analyze…**. Pick **Selected track** or **All results**. All results includes matching tracks below the scroll area. Check the selection if you changed your search. Choose any combination of **BPM and beat grid**, **Key** and **Loudness**, then click **Analyze**. Track details shows the measured loudness and sample peak.

- Analysis fills missing values by default. **Replace saved BPM** and **Replace saved key** apply to this run only. Manual grids and manually entered keys stay protected. Loaded tracks and locked grids are skipped. To review a loaded track, use its BPM control.
- Set a range within 30–300 BPM. Choose **Full track** (default) or **First** 6–1800 seconds for BPM and key. Loudness and waveforms always cover the full file. Gold underlines mark partial estimates. Hover over the value or open Track details to see the duration. Check drift in later sections before relying on the grid. **Save import fields** saves the fields, range and window for future background imports. Turn **Analyze on import** off in the Library menu to prepare waveforms and metadata only. Explicit deck loads still prepare the full track.
- **Pause queue** holds remaining work. **Cancel preparation** clears the waiting queue, including other background imports. It retains registered tracks and completed results. After a restart, run Analyze again to fill missing values. Replacement requests expire when you quit.
- An unknown key leaves any prior key in place. The status shows the last reason for an unknown result. Check by ear before relying on Key Sync.

To enter a known key, unload the track, release its grid lock and right-click its title. Choose **Track details… → Musical key**. Enter a standard key such as C#m, a Camelot value such as 8A or an Open Key value such as 1m. Click **Save**. Use **Clear key** and save to let detection try again.

The Rust library now records manual keys, batch grid ownership and nondefault import settings. Back up the library before switching previews. Older Rust previews can reject files containing those new fields. The original Open Play app uses separate storage.

### Continue to the next track

Click **Autoplay off** in the library header to turn it on for the current session. Each deck that finishes forward playback follows the visible order in All tracks, the selected crate or Prepare. Search and sorting matter. The last track stops. If playback removed the current song from Prepare, the next choice is the first remaining visible song. If that choice leaves Prepare before loading finishes, the waiting deck stays stopped even if you add the song back. Pressing **Remove** or the **Clear Prepare** confirmation cancels the affected automatic starts. Release on the button to edit the queue. Repeat and active loops take priority.

The next file loads after the track ends, so expect a pause between songs. Mix between two decks for a continuous transition. **Next** shows which file is loading. Press **Stop** to cancel for one deck, even as the track ends. When C and D are stopped, pressing **2 decks** cancels their pending automatic starts and leaves A and B alone. Switching back ignores tempo messages sent while C and D were hidden. **Pause all** immediately stops every deck and cancels pending starts. Turning Autoplay off leaves files you dropped onto decks queued to load paused. Manual Play, Cue, hot cues, seeking and replacement take priority. Pressing **Load**, **Double** or **Unload** cancels the destination deck’s pending automatic start immediately. Release on the button to commit the action or drag away to cancel it. A failed file leaves the original track stopped. Opening History turns Autoplay off. Starting the app or restoring a backup leaves it off.

### Prepare a set and keep a play history

Press **Cmd+F** or **Ctrl+F** to focus library search, including when there are no results. Click a title and use **↑** and **↓** to move through the current results. **Shift+←** loads A and **Shift+→** loads B. Pause a playing deck before replacing its track. A selection hidden by search can’t be loaded this way.

Drag a title onto **Prepare** or select it and press **Cmd+P** on Mac or **Ctrl+P** on other platforms. You can also right-click a title and choose **Add to Prepare**. Open **Prepare** above the song list to search, preview and load queued tracks. A track appears once. Starting playback takes it off the list unless **Library ▾ → Retain tracks in Prepare** is on. Loading a track or auditioning Cue leaves it queued. **Clear Prepare…** asks before removing the entire queue, including tracks hidden by search. It leaves music and crate membership alone.

**History** shows the newest plays first with the deck and local time. Switching between Prepare and History restores queue order or newest first, respectively. Repeated starts get separate entries. To insert a missed play, right-click a title and choose the deck beside **Insert in History**. Hover over a title to see its lifetime play count. Inserting a play leaves Prepare and the count unchanged. **Remove** affects just that occurrence.

Choose **History → Current ▾ → New session** to archive the current set. Open an earlier set from the same menu to review it. Archived plays are read-only. Choose **Export History CSV…** to save the selected session in play order, regardless of sorting or filters. Use a new filename. The CSV includes title, deck number (A–D as 1–4), UTC time, artist and the manual-entry flag. It excludes paths and audio.

## Storage and limits

### Files and playlists

Open **Library ▾ → Files and playlists…**. Choose **Rescan library** after a drive disconnects or returns. It checks paths without decoding the whole collection. For a previously failed file, it compares the returning audio with its saved fingerprint. Use **Retry** if there’s no fingerprint yet. For tracks that moved, choose **Search folder…** on the drive where the originals now live. The search includes subfolders. It offers only unique matches against a saved fingerprint of the decoded audio. Hover over each proposed match to compare full paths. Uncheck any you want to skip, then choose **Relink matched tracks**. Each selected pair is checked again. If you import new paths or relink tracks while reviewing results, run **Search folder…** again before applying them. **Cancel** leaves earlier changes in place. Use **Discard matches** to dismiss the proposals before applying them.

Relinking changes references while keeping your cues, crates and waveform previews. Loaded decks keep their audio in memory. For unresolved rows, reconnect the original drive and rescan or reimport the original path. Use **Relink** for a moved file. On Mac, even another name or link to a file already used by a different row is refused. Use **Retry** for a missing saved deck.

**Find duplicate names** groups entries by **Same title** or **Same audio**. If you already imported a moved track as a second entry, open **Same audio**, select **Fallback for** on the missing entry, choose the matching copy and confirm. Open Play checks the decoded audio before accepting the copy. Both rows keep their own paths, cues, tags, previews and crate positions. The copy supplies audio only when the original path is missing. A different recording at either path fails verification when used. Return here and select **Undo** to remove the fallback, even after reopening. Back up first if you plan to use an older Rust preview, which may reject the new field.

**Import playlist…** reads a UTF-8 M3U or M3U8 file into a new crate. To append to an existing manual crate, drop the playlist on its name or into its open track list. A mixed drop adds loose tracks, playlist entries and folder contents in the order received. Relative paths start at the playlist’s folder. Each local path appears once in first-seen order, even when the file is offline. Streams are unsupported. Choose a crate and **Export M3U8…** to write a new playlist in crate order, including visible subcrate members. The export contains full local paths, which can reveal private folder names. It excludes audio, cues and grids.

### Library backups

Use **Library ▾ → Export backup** and choose a new JSON filename. The backup contains references to your music, including local paths. Keep it private. Music stays on its original drive. Export to a local folder that supports hard links, then copy the JSON to another drive if needed.

For **Restore backup**, pause all decks, release Cue, finish recording and let analysis and saving finish. Review the track and crate counts before choosing **Replace library**. Cancel keeps your current set. Replacement unloads paused tracks and replaces the library, mixer preferences and saved deck assignments. Click **Restore decks** separately to reload the saved tracks paused.

In a persistent session the app first saves an `open-play-before-restore-*.json` recovery copy beside the library. You can restore that file to undo a replacement. Temporary sessions have no automatic recovery copy. This format is for the native Rust library. Import from the previous Electron app remains separate.

The fresh library at `~/Library/Application Support/Open Play Rust/library.json` contains file paths, durations, tags, crates, Prepare, current and archived History, BPM, key estimates, grid corrections, hot cues, saved loops, session positions and compact previews. Temporary mode skips that file. Use **Relink** to choose a moved original. Loads, restores and relinks check a saved SHA-256 fingerprint of the decoded stereo samples and sample rate. Re-encoding or a change in decoder output can require a separate import. Older rows use duration and compact preview when available until a successful decode stores the fingerprint. That first comparison can miss differences. If a path was reused, relink the original first, then import the new recording separately. After a partial restore, reconnect the drive or relink and click **Retry** on the missing deck to restore its saved position paused. A rejected replacement no longer cancels a queued retry for the original. Loaded audio remains in memory until unload, replacement or exit. Keep your own backups. The app neither modifies original music nor imports the existing Electron profile.

A large import registers file references over multiple frames. **Pause queue** holds background analysis after the current file. Requested deck loads still get priority. **Resume** continues the pending previews. A normal quit saves the remaining references without decoding them. In **Library ▾**, choose **Cancel preparation** to clear background work. Registration continues and completed previews stay available. An active decode can finish. Its result is discarded unless a deck needs it. After reconnecting your drives, choose **Prepare missing previews** to fill gaps, including after a restart.

One worker decodes one file at a time. Each deck can hold up to 256 MiB of stereo float PCM including overview data, roughly 12.7 minutes at 44.1 kHz. Budget up to 1 GiB for four loaded decks, another 256 MiB during replacement, up to 5 MiB of waveform cache per track and additional decoder, rendering and application overhead. A cleanup worker can briefly hold up to four queued track references plus the buffer being released. The queue falls back to local release when full. These figures describe individual allocations. Peak resident memory still needs measurement. A missing source after a completed load does not remove those samples. A physical disconnect during a set still needs a live check.

### Pitch and key

Click a deck letter to open **Performance**. Turn **Key Lock** on to keep pitch steady when tempo changes. With the panel closed and no control focused, F5 toggles A and F10 toggles B. **Key −** and **Key +** shift by one semitone up to two octaves either way. Both enable Key Lock. **Reset key** returns to zero with the lock on. Turning the lock off retains the shift.

**Key Sync** chooses a compatible shift using detected keys. It considers other Key Sync decks first, then the first playing deck with a recognized key, then a paused deck. Turn it off to keep the current shift. Use Beat Sync separately for tempo and timing.

In **Performance → Pitch Play**, Shift-press a pad to select its hot cue or set an empty one. Choose Down, Middle or Up. Hold a pad with the mouse, Space or Enter to play the selected cue at the displayed semitone offset. Release to return paused, or press Space during a mouse hold to keep playing. On an already playing deck the cue jump continues unless Slip is enabled. Slip keeps the original clock running and rejoins it on release. The shift remains until you change it or reset the key.

The native mixer reads short overlapping stereo windows from the loaded track. Pitch changes leave the beat clock and overview positions on the original timeline. Check attacks, vocals and short loops by ear before relying on the preview in a set. Additional pad modes, effects, migration and hardware controls remain in the port backlog.

## Verification

`cargo test --locked` exercises generated PCM, cue and mixer behavior, decoding, the library and output-buffer error handling. For an optional muted end-to-end check, choose four rhythmic files within ±16% of the first tempo with detectable grids and non-silent passages. The test uses the platform path separator, a temporary library and offscreen egui input.

```sh
OPEN_PLAY_TEST_TRACKS="/music/a.mp3:/music/b.mp3:/music/c.mp3:/music/d.mp3" \
  cargo test --locked local_four_deck_mix -- --ignored --nocapture
```

Four local MP3s near 128, 125, 127 and 125 BPM produced nonzero channel peaks and finite mixed samples. The offscreen check drove Play on all four decks, armed B, synced C and D, restarted the group, resized a loop, adjusted A, released a nudge, rejected hiding playing decks, paused all, returned through both layouts and retried a failed save and reopened four saved previews with the grid shift intact. Eight local estimates agreed with an earlier analyzer within 0.004 BPM. That comparison cannot establish the true beat or downbeat. This does not measure device latency, long-session dropouts, native window behavior or what a listener hears.

A muted restore rejected a one-sample change at the original path even though both persisted previews matched. After relinking, **Retry D** returned to 3.5 seconds paused while A stayed in play. A separate muted recovery check moved a generated WAV after loading, rendered to its end, relinked it, reopened an isolated library and clicked Restore decks. All four positions returned paused, a saved hot cue started at its timestamp and the original bytes matched. A separate muted child process exited after the first completed checkpoint without shutdown cleanup. With D’s file missing, A–C loaded and the last complete snapshot survived. Restoring the file and reopening returned all four paused with D at 3.5 s. This does not cover a power loss during a write or a physical disconnect. Key tests used controlled chord and noise inputs. Accuracy on real music remains open.


### Native window timing

For one cold replacement in the real window, use five different local tracks. The first four need compatible beat grids. Expect a temporary window that can come to the front and closes automatically. The probe opens no audio device and stores no library.

```sh
cargo run --release --locked --features window-trace -- --trace-replacement "$A" "$B" "$C" "$D" "$NEW"
```

The check starts all four decks, links B–D to A and pauses D to load the fifth file. It checks continued A–C playback, follower phase against the detected grids, the paused assignment and five stored previews. It measures gaps between native updates and reports time inside the UI, including waveform lanes and library rendering. The eframe timer includes tessellation and painting but excludes the swap. The timers overlap and have different boundaries. Neither measures physical display time or audible alignment. Avoid attaching a sampler while collecting these gaps.

At 1360 × 900 points and 2× scale, the first diagnostic run overlapped a process sampler. Two of 1,921 replacement intervals exceeded 33 ms, with a peak of 98.08 ms after 0.29 ms of UI work. The follow-up added eframe timing and ran without that sampler on the same five files.

| Follow-up during replacement | Intervals | Median | 95th percentile | Longest | Above 33 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Native update start to next update start | 827 | 8.32 ms | 13.33 ms | 13.80 ms | 0 |

The assignment frame spent 0.59 ms in the UI. The largest eframe time excluding swap was 2.38 ms during replacement. Both runs retained A–C playback, reported grid residual below 0.0001 beat, and left D paused. All five file hashes and modification times were unchanged. The earlier gap remains unexplained. This short run cannot establish long-session stability.

### Muted replacement check

With the same file variable, run `cargo test --release --locked muted_four_deck_replacement -- --ignored --nocapture`. The check drives the 16-second view at 1360 × 900, pauses D and loads A’s source into D again. It checks the three advancing transports, their track identities, both follower offsets, retirement of D’s old buffer and the new paused position. Set `OPEN_PLAY_SWITCH_LANES=1` for the same check with a header click during D’s decode. It asserts the direction changed while the request was pending. Alternatively, set `OPEN_PLAY_SWITCH_CRATE=1` to open a two-track crate from empty search results during the load and check its previews. CPU timings cover offscreen egui drawing and tessellation. They exclude GPU presentation, the native window and audio devices.

| Local observation | Frames | Median | 95th percentile | Worst |
| --- | ---: | ---: | ---: | ---: |
| Before deferred buffer release | 32 | 2.38 ms | 18.21 ms | 26.51 ms |
| With deferred release | 50 | 3.46 ms | 11.93 ms | 50.22 ms |

The handoff frame took 2.59 ms in the second run. The worst frame occurred earlier. The two short samples cannot isolate the cause. Keep stalls open. The library writer now serializes one snapshot at a time off the UI thread. A forced write collision followed by retry retained an intervening rename. The minimum-window check clicked B mute and opened the routing menu at 970 × 700.

A follow-up with four different local tracks separated time spent in the waveform lanes from the rest of the UI. The view now keeps a small rolling set of source-aligned columns for each deck. Only newly visible columns need sample reads. A seek, zoom or replacement refreshes the relevant bins. The cache holds no strong reference to the original audio.

| Same second set of four files | Frames | Median | 95th percentile | Worst | Handoff |
| --- | ---: | ---: | ---: | ---: | ---: |
| Before scrolling reuse | 89 | 3.11 ms | 19.00 ms | 42.41 ms | 15.38 ms |
| With scrolling reuse | 150 | 1.20 ms | 6.24 ms | 30.00 ms | 0.93 ms |
| With static overview reuse | 41 | 0.75 ms | 2.75 ms | 10.18 ms | 0.68 ms |

On the first two runs’ slowest frames, elapsed time inside the waveform lanes was 40.56 ms and 0.25 ms respectively. These short samples include OS scheduling delays. The second run still exceeded a 16.7 ms frame interval. In the third run, the slowest frame used 0.74 ms of thread CPU. Of 10.18 ms elapsed, 9.88 ms was in tessellation and 0.13 ms in waveform lanes. This points to time off CPU but does not identify a scheduling cause or establish a sustained frame rate. Native window presentation remains unmeasured.

In that muted session both follower readouts showed 0 ms against A with D paused. Separate generated-sample checks covered Sync through a 120 to 125 BPM marker, visible state for a 150 BPM marker beyond the range, and exclusion of a transient at a saved loop’s OUT. An offscreen recovery check clicked In, Out, save, exit, marker, undo and marker again. It rejected a different WAV of the same duration, then accepted the moved original and recalled the saved loop paused on another deck after restart.


### Library activity during a mix

A new analysis result updates the affected track in the current search and sort. Equal values retain the original crate order, including when descending. Crate edits, multiple changes between frames and new searches still use a fresh query. Cue, loop and grid-lock saves leave the query alone.

In a focused muted run, four decks played a generated WAV while a second file finished analysis inside a 10,001-track crate. The other 10,000 rows were synthetic. The changed-row query took 0.036 ms against 5.78 ms for a full search and length sort of the same rows. The resulting track IDs matched in order. These timings cover one query on one Mac and exclude display work.

With eight distinct local tracks in `OPEN_PLAY_TEST_TRACKS` and the first four compatible for Sync, run `cargo test --release --locked muted_library_under_load -- --ignored --nocapture`. This opt-in check adds 10,000 synthetic rows with compact previews to an isolated library. Four real decks play in memory while another four tracks import. It scrolls, searches, writes a hot cue and verifies the saved library before shutdown.

A local offscreen run at 1360 × 900 and 16 s zoom measured 162 frames. Median was 0.78 ms, p95 was 3.18 ms and worst was 10.57 ms including tessellation. All four positions advanced, the three followers stayed within 0.0001 beat of the master grid, and all 10,008 previews and the cue reopened from disk. The run exercised 106 distinct synthetic rows. This short check excludes GPU presentation, audible output and controller input.
