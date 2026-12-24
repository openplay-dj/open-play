# Serato-first comparison and evidence

**On packaged builds**, choose Settings → Layouts → Serato hybrid for library previews. Use Import, select each row and choose Load. The later development source adds previews to plain Serato style and accepts targeted drops. Keep your original files and backups.

## What changes for a Serato DJ

| Task | Reference | Open Play decision |
|---|---|---|
| Prepare music | [Serato supports Finder import and folder-to-crate creation](https://support.serato.com/hc/en-us/articles/223446528-Adding-files-to-the-Serato-DJ-Pro-Library). | [Workspace drops](../../../prototype/library-drop.js) import audio locally. Drop a folder on CRATES to create a named crate or add files to a manual crate. Native Finder drops and migration of third-party crates, cues, grids and loops remain unverified. |
| Match tempo | [Serato Simple Sync](https://support.serato.com/hc/en-us/articles/226378287-Simple-Sync-No-Beatgrids) can use transients. [Snap](https://support.serato.com/hc/en-us/articles/227785587-Sync-Preferences) uses the grid for the initial match. [Shared pitch](https://support.serato.com/hc/en-us/articles/115004047148-Relative-Pitch-Tempo-Control-Simple-Sync) has a relative DVS exception. | Default Simple with Snap matches tempo on a paused follower. Start on beat. While playing, judge the actual kicks at NOW. Different bar numbers are normal. A subsequent pitch gesture should keep local tempos together. This does not imply continuous tracking. |
| Choose a master | [rekordbox 7.3 Performance, p. 169](https://cdn.rekordbox.com/files/20261125175011/rekordbox7.3.0_manual_EN.pdf#page=169) uses an analyzed grid and playing reference deck. | Keep A as MASTER. Simple, Smart armed launch and a physical controller are separate tests. Compare temporary Cue independently from headphone monitoring. |
| Load from a marker | REQ-020 distinguishes downbeat, cue and explicit start intent. | The ordinary [load path](../../../prototype/app.js) selects a supplied position, first cue or zero. Check a 2.5 s downbeat and 9 s cue with each preference before promising the reference behavior. This is a source finding. |

## Private Sync and recovery

[Private 0.1.162](../../prototype/desktop-0.1.162-playback-shared-pitch.json) packages source 2f99fba. Six archive checks passed. The arm64 app passed local signature verification. [Recovery readbacks](../../prototype/desktop-0.1.162-playback-recovery.json) include both archive digests. Separate hidden, muted Electron 44.9.0 processes served the packaged renderer bytes on loopback with physical output disabled.

1. In a disposable 161 profile, import two diagnostic WAVs. Leave A at zero and B at 3 s with hot cue 1. Quit and compare a closed copy byte for byte.
2. Open the disposable profile with 162. Set A to 126 BPM and B nominally to 120 with a 125 BPM marker at 2 s. With B past the marker, engage Simple Sync with Snap. On both decks, rate times local BPM read 126, then 127.26 after A +1%, then 125 after B reset. No start.
3. Reopen with 162, then restore the closed copy with 161. Both file hashes, lengths, positions and cue matched the seed in each case. Both decks stopped. This leaves the standalone main process, physical gestures, listening and public signed upgrade open.

## Library after 162

[Source 924902a](https://github.com/openplay-dj/open-play/commit/924902aa93a4619dfe6ce15623a47acf0891e65f) was checked in isolated, muted Chrome at 1512 × 982. Only Open Play was driven. File drops used browser drag events with local fixture paths. No Finder gesture, vendor session or music database was involved.

- Space on Columns → Preview waveform hid and restored the column. All music showed ten 150 × 22 images. The first two flat images are constant-level diagnostic WAVs. The others are demo rows.
- A folder containing a nested pair of WAVs became Session crate. Dropping Zed, Alfa, Zed onto Warm up added just Zed then Alfa. Song sorted up, down and back to saved order. Reload retained the order and the two folder previews. Dropping a crate onto Prepare left it visible.
- B loaded Zed paused. A multi-file drop left B alone. While Alfa was waiting on a file read for B, a second explicit load chose Zed again. After releasing the read and draining the queue with a drop on A, A held Alfa and B retained Zed. No voices.
- The first reload restored the rows but reverted to rekordbox. The settings validator discarded the workspace field. A focused reload after repair showed serato in storage, runtime state and the page before and after reload, with a visible thumbnail and stopped transport.

![Open Play in Serato style showing the ten preview rows and Session crate](serato-library.png)

## Earlier observations

- **FADER-BASE and FADER.** At source 26d182f, the [controlled test](../../../prototype/simple-sync-preparation.test.mjs) used a real AudioEngine with synthetic timing endpoints. B nominal 120 at 3 s after a 125 BPM marker at 2 s matched A at 126. A 1% increase gave 127.26 versus 132.5625 BPM. In [188498e](https://github.com/openplay-dj/open-play/commit/188498e21d8d4721a903f5c42b1d269b57a6f4fc), both reached 127.26. Moving B back to 1× gave both 125 with B paused and no start. Four focused tests passed, including Smart rollback. No listening. The private 161 package predates this change.
- **PREVIEW and SWITCH.** At 26d182f in isolated muted Chrome at 1512 × 982, using the workspace Layouts buttons and eight demo rows, Serato hybrid, rekordbox style and Traktor flat each displayed a Preview header and a loaded thumbnail. Serato style, Traktor style and Original hybrid hid Preview. All six showed eight rows and zero decks playing. Original hybrid was checked separately from a fresh workspace. This checks visibility, not every thumbnail or uninterrupted switching through all six.
- **HELP.** Prior deployment dpl_5rBpWfvvLuB39rqbWvrZV1jji5nj at phone width opened Your first mix via Contents. Searching Simple Sync produced five results with Beatmatching and Sync first. That evidence is specific to the [published guide](https://open-play-help.vercel.app/).
- **Release.** [Private 161 inspection](../../prototype/desktop-0.1.161-playback-first-mix.json) covers package contents. [Public 152](../../delivery/MAC_PREVIEW_152_2026-11-13.json) has separate installer evidence. Neither verifies the next binary or owner listening. Earlier master settings may differ. Compare the same song, section, route, speed and OS volume, then account for trim, Auto Gain, channel levels, EQ, effects, limiter and master.

## Installed reference evidence

REA 7.2.0 read the installed bundles offline. No launch, attachment, live deck changes, vendor databases or music were needed. The feature names below are corroborating evidence only. No binary, artwork, proprietary resource dump or private machine path is included here.

| Target and scope | Evidence ID | Observation and limits |
|---|---|---|
| Serato DJ Pro plist | `ev_7415127b526977e9dbf53272136f05ccedc8a8ccf0f743257dc41109ae7f5122` | com.serato.seratodj 4.0.10 |
| Serato executable, UTF-8 bytes 37472000–37693999 | `ev_dd5efd87bd79b382d54e15120ddf692fed98b97b67f116a414dcfb259dfae369` | Offsets 37497999 and 37498071 distinguish missing grid and tempo. 37536360 and 37536372 name Simple and Smart. 37689101 references analysis. No runtime or current settings inference. |
| rekordbox plist | `ev_294636c1435fc0215b6497a6642b9056c1f744e206831f61f0b6dacfcc7ec247` | com.pioneerdj.rekordboxdj 7.3.0.0379 |
| rekordbox DDJ-FLX4.midi.csv | `ev_1291a508e1ce55d04272ec46d1c8fa34a502aff4637fe8d3acd2780a62e6a3fb` | Mapping offsets 424, 835, 2360 and 3654 distinguish Load, Cue, Sync and headphone Cue. One shipped mapping gives no Hercules or physical routing evidence. |

Serato executable SHA-256 `1df36a8907bf3034b174aeab7c6ceb46a87493f78704c14934eb7210e3fdd2f5`. Mapping SHA-256 `f0ad95f8bd843bcec42e4de0041fd6f847cb86b1b7d0001270cb838c2a05ba09`.
