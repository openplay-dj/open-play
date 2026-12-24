import { descendantIds } from './library.js';

const crateType = 'application/x-openplay-crate';
const targets = '[data-drop-deck],[data-crate],#crates,#tracks';
const audioFile = /\.(?:aiff?|aifc|flac|mp3|m4a|aac|ogg|opus|wav|wave|webm)$/i;

async function folderFiles(directory, files = []) {
  const reader = directory.createReader();
  const children = [];
  for (;;) {
    const batch = await new Promise((ok, fail) => reader.readEntries(ok, fail));
    if (!batch.length) break;
    children.push(...batch);
  }
  children.sort((a, b) => a.name.localeCompare(b.name, undefined, {numeric: true}));
  for (const child of children) {
    if (child.name.startsWith('.')) continue;
    if (child.isDirectory) await folderFiles(child, files);
    else if (child.isFile && audioFile.test(child.name))
      files.push(await new Promise((ok, fail) => child.file(ok, fail)));
  }
  return files;
}

// Capture the drop while the browser still grants access to the data store.
function snapshot(transfer) {
  const items = Array.from(transfer.items || []).filter(item => item.kind === 'file');
  if (!items.length) return Array.from(transfer.files);
  return items.map(item => {
    const entry = item.webkitGetAsEntry?.();
    return entry?.isDirectory ? entry : item.getAsFile();
  });
}

export function installLibraryDrop({
  state, engine, load, deckLoadRequests, trackById, importFiles, stemCrate,
  renderCrates, renderTracks, persist, notify, busy,
}) {
  const latest = new WeakMap();
  const crateById = id => state.crates.find(c => c.id === id);
  const idle = d => d.index < state.deckCount && state.decks[d.index] === d
    && !d.playing && !d.processing && !d.playQueued && !busy(d);

  function claim(d) {
    const request = {};
    latest.set(d, request);
    const track = d.track, generation = deckLoadRequests.get(d);
    const token = engine.startTokens.get(d.index), ready = idle(d);
    return () => ready && idle(d) && latest.get(d) === request && d.track === track
      && generation === deckLoadRequests.get(d) && token === engine.startTokens.get(d.index);
  }

  function addToCrate(crate, tracks) {
    const before = crate.tracks.length;
    crate.tracks = [...new Set([...crate.tracks, ...tracks.map(t => t.id)])];
    persist();
    renderTracks();
    return crate.tracks.length - before;
  }

  async function external(items, deck, target, sidebar) {
    const current = deck && claim(deck);
    const captured = crateById(target);
    const collection = state.crates;
    const groups = [];
    let loose = [];
    for (const item of items) {
      if (!item) throw Error('Cannot read this drop. Choose the files with Import.');
      if (item.isDirectory) {
        const files = await folderFiles(item);
        if (sidebar && !target) groups.push({name: item.name, files});
        else loose.push(...files);
      } else loose.push(item);
    }
    if (loose.length) groups.push({files: loose});
    if (!groups.some(g => g.files.length)) return notify('No supported audio files found.');
    for (const {name, files} of groups) {
      if (!files.length) continue;
      const imported = await importFiles(files, {preserveSelection: true});
      const tracks = imported.filter(t => trackById(t.id) === t);
      if (!tracks.length) continue;
      const warning = imported.length !== files.length || imported.some(t => t.storage !== 'saved');
      if (deck) {
        if (items.length === 1 && !items[0].isDirectory && current()) {
          await load(deck.index, tracks[0].id, {skipDouble: true});
        } else if (!warning) notify('Imported to library. Drop one file on an idle deck to load.');
        continue;
      }
      let crate = captured;
      if (name && state.crates === collection) {
        crate = {id: crypto.randomUUID(), name, tracks: [], smart: false};
        state.crates.push(crate);
        renderCrates();
      }
      if (crate && state.crates.includes(crate) && !crate.smart) {
        const added = addToCrate(crate, tracks);
        if (!warning) notify(added ? `Added ${added} to ${crate.name}` : `Already in ${crate.name}`);
      } else if (captured && !warning) notify('Imported to library. Choose a manual crate to add tracks.');
    }
  }

  function moveCrate(id, target) {
    const crate = crateById(id);
    if (!crate) return;
    if (target !== 'all' && !crateById(target)) return notify('Choose a crate or All music.');
    if (descendantIds(state.crates, id).has(target)) return notify('A crate cannot be its own descendant.');
    crate.parent = target === 'all' ? '' : target;
    persist();
    renderCrates();
    renderTracks();
  }

  document.addEventListener('dragstart', e => {
    const track = e.target.closest('[data-track]'), crate = e.target.closest('[data-crate]');
    if (track) {
      e.dataTransfer.setData('text/plain', track.dataset.track);
      e.dataTransfer.effectAllowed = 'copyMove';
    } else if (crate && crateById(crate.dataset.crate)) {
      e.dataTransfer.setData(crateType, crate.dataset.crate);
      e.dataTransfer.effectAllowed = 'move';
    }
  });
  const allow = e => {
    if (!e.target.closest(targets + ',[data-sample-drop],[data-scratch-drop]')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = [...e.dataTransfer.types].includes(crateType) ? 'move' : 'copy';
  };
  document.addEventListener('dragenter', allow);
  document.addEventListener('dragover', allow);
  document.addEventListener('drop', e => {
    if (!e.target.closest(targets) || e.target.closest('[data-sample-drop],[data-scratch-drop]')) return;
    e.preventDefault();
    const deck = state.decks[Number(e.target.closest('[data-drop-deck]')?.dataset.dropDeck)];
    const target = e.target.closest('[data-crate]')?.dataset.crate;
    if (e.dataTransfer.files.length || [...e.dataTransfer.types].includes('Files')) {
      const destination = target || (e.target.closest('#tracks') ? state.crate : undefined);
      void external(snapshot(e.dataTransfer), deck, destination, !!e.target.closest('#crates'))
        .catch(error => notify(error.message));
      return;
    }
    const moved = e.dataTransfer.getData(crateType);
    if (moved) return target && moveCrate(moved, target);
    const track = trackById(e.dataTransfer.getData('text/plain'));
    if (!track) return;
    if (deck) return void load(deck.index, track.id);
    if (target === 'stems') {
      void stemCrate.add(track).catch(error => notify(error.message));
      renderTracks();
    } else if (target === 'prepare') {
      if (!state.prepare.includes(track.id)) state.prepare.push(track.id);
      persist();
      renderTracks();
      notify('Added to Prepare');
    } else {
      const crate = crateById(target);
      if (crate && !crate.smart)
        notify(addToCrate(crate, [track]) ? `Added to ${crate.name}` : `Already in ${crate.name}`);
    }
  });
}
