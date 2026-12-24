import {colors} from './fixtures.js';
import {validateMetadata} from './library-state.js';
import {normalizeStemCrateTrack} from './stem-crate.js';

async function identify(file, bytes, index) {
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  const contentHash = Array.from(new Uint8Array(digest), x => x.toString(16).padStart(2, '0')).join('');
  return {
    id: 'local-' + contentHash, contentHash, file,
    title: file.name.replace(/\.[^.]+$/, ''),
    artist: 'Local file', album: 'Imported',
    type: file.name.split('.').pop().toUpperCase(),
    bpm: 0, key: '—', duration: 0, rating: 0, plays: 0,
    color: colors[index % colors.length],
    cues: [], savedLoops: [], grid: null, gridMarkers: [],
    comment: 'Local audio. Analysis estimates remain editable.',
  };
}

function admitTrack(candidate, {state, trackById, rejectMetadata}) {
  const existing = trackById(candidate.id);
  if (existing) {
    existing.file = candidate.file;
    existing.duration = candidate.duration;
    existing.missing = false;
    return existing;
  }
  try {
    Object.assign(candidate, validateMetadata(state.localTags[candidate.contentHash] || {}, candidate));
  } catch (error) {
    rejectMetadata(error);
  }
  normalizeStemCrateTrack(candidate);
  candidate.analyzed = true;
  state.tracks.push(candidate);
  return candidate;
}

export async function importAudioBatch(files, context) {
  const imported = [], failures = [];
  let saved = 0;
  for (const file of files) {
    if (!file.size) {
      failures.push(`${file.name} (empty file)`);
      continue;
    }
    let bytes, candidate;
    try {
      bytes = await file.arrayBuffer();
      candidate = await identify(file, bytes, imported.length);
      // Decode before replacing a library entry or changing selection.
      await context.engine.buffer(candidate);
    } catch {
      failures.push(`${file.name} (could not read audio)`);
      continue;
    }
    const track = admitTrack(candidate, context);
    if (await context.saveLocalAudio(track, file, bytes)) saved++;
    imported.push(track);
    if (!context.preserveSelection) context.state.selected = track.id;
  }
  context.state.localAudio.lastImportFailures = failures;
  const counts = [`${imported.length} imported`, `${saved} saved locally`];
  if (saved < imported.length) counts.push(`${imported.length - saved} session-only`);
  if (failures.length) {
    const first = failures[0];
    counts.push(`${failures.length} failed — ${first.length > 64 ? first.slice(0, 61) + '…' : first}`);
  }
  const action = failures.length || saved < imported.length ? ' Open Files for details.' : '';
  return {imported, message: counts.join(' · ') + '.' + action};
}

export function localAudioStatus({tracks, localAudio}) {
  const saved = tracks.filter(t => t.storage === 'saved').length;
  const temporary = tracks.filter(t => t.storage === 'session');
  const failures = localAudio.lastImportFailures || [];
  const lines = [`${saved} imported ${saved === 1 ? 'track' : 'tracks'} saved locally · ${temporary.length} session-only.`];
  if (temporary.length) {
    const names = temporary.map(t => t.file?.name || t.title).join(', ');
    lines.push(`Session-only tracks include ${names}. Use Retry local audio storage before quitting.`);
  }
  if (localAudio.error) lines.push('Saving warning: ' + localAudio.error);
  if (failures.length) {
    const count = failures.length;
    lines.push(`${count} ${count === 1 ? 'file' : 'files'} failed to import — ${failures.join(', ')}.`,
      'Check the original files and choose them again.');
  }
  lines.push('Keep your original files. Browser storage may be cleared or limited by available disk space.');
  return lines.join(' ');
}

export function bindLocalAudioStatus({state, $, notify, retryLocalAudio}) {
  $("#files-result").textContent = localAudioStatus(state);
  $("#files-import").onclick = () => $("#audio-files").click();
  const button = $("#files-save-local");
  button.onclick = async () => {
    button.disabled = true;
    try {
      const count = await retryLocalAudio();
      const result = $("#files-result");
      if (result) result.textContent = localAudioStatus(state);
      notify(state.localAudio.error || `${count} session tracks saved locally.`);
    } catch (error) {
      notify(error.message);
    } finally {
      if (button.isConnected) button.disabled = false;
    }
  };
}
