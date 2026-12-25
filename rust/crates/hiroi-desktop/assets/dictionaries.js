// Dictionaries: Yomitan dictionaries and Hiroi's collection in (with their progress) and out,
// their order and switches, and their updates (the phone's: each dictionary's update link asked
// for its latest revision, the newer ones downloaded and imported in place of the old ones).
import { html, useState, useEffect, ask, confirm, Note } from './ui.js';

function UpdateDialog({ list, onDone }) {
  const [ticked, setTicked] = useState(new Set(list.map((it) => it.id)));
  const toggle = (id) => setTicked((before) => {
    const next = new Set(before);
    if (!next.delete(id)) next.add(id);
    return next;
  });
  return html`
    <div class="scrim">
      <div class="dialog" role="dialog" aria-modal="true">
        <h2>Update dictionaries</h2>
        <p>Download and import the new versions of the ones ticked? Each one replaces the old one once it's imported, keeping its place, its switch and the settings that name it. Big dictionaries take a few minutes.</p>
        ${list.map((info) => html`
          <label class="check-line"><input type="checkbox" checked=${ticked.has(info.id)} onChange=${() => toggle(info.id)} />
            <span><b>${info.title}</b><br /><span class="note">${info.revision} → ${info.latest}</span></span></label>`)}
        <div class="buttons">
          <button onClick=${() => onDone(null)}>Later</button>
          <button class="default" disabled=${ticked.size === 0} onClick=${() => onDone([...ticked])}>Update</button>
        </div>
      </div>
    </div>`;
}

export function DictionariesPage({ shown }) {
  const [state, setState] = useState({ list: [], working: false, weekly: false, banner: null, updates: [] });
  const [selected, setSelected] = useState(null);
  const [work, setWork] = useState({ working: false, progress: null, text: '' });
  const [offer, setOffer] = useState(null);
  const [error, setError] = useState(null);

  const load = () => ask({ type: 'dictionaries' }).then((it) => {
    setState(it);
    if (it.working) setWork((before) => ({ ...before, working: true }));
  }, (e) => setError(e.message));

  useEffect(() => {
    load();
    const offs = [
      hiroi.on('dictionaries', load),
      hiroi.on('dictionaryWork', (message) => setWork(message)),
    ];
    return () => offs.forEach((off) => off());
  }, []);
  useEffect(() => { if (shown) load(); }, [shown]);

  const busy = work.working;
  const info = state.list.find((it) => it.id === selected);
  const run = (question) => ask(question).then(load, (e) => setError(e.message));

  const importFiles = async () => {
    const paths = await ask({ type: 'chooseFiles', files: 'dictionaries' });
    if (paths.length) run({ type: 'importFiles', paths });
  };
  const exportCollection = async () => {
    const [path] = await ask({ type: 'chooseFiles', files: 'collection' });
    if (path) run({ type: 'exportCollection', path });
  };
  const remove = async () => {
    if (info && await confirm(`Delete ${info.title}?`, 'Delete')) run({ type: 'deleteDictionary', id: info.id });
  };
  const offerUpdates = (ids) => {
    const list = state.list.filter((it) => ids.includes(it.id) && it.update);
    if (list.length) setOffer(list);
  };
  const check = async () => {
    setWork({ working: false, progress: null, text: 'Checking for updates…' });
    try {
      const checked = await ask({ type: 'checkUpdates', quiet: false });
      setWork({ working: false, progress: null, text: checked.text });
      const fresh = await ask({ type: 'dictionaries' });
      setState(fresh);
      const list = fresh.list.filter((it) => checked.found.includes(it.id) && it.update);
      if (list.length) setOffer(list);
    } catch (e) {
      setError(e.message);
    }
  };

  return html`
    <div class="buttons-row">
      <button disabled=${busy} onClick=${importFiles}>Import…</button>
      <button disabled=${busy} onClick=${exportCollection}>Export the collection…</button>
      <button disabled=${busy} onClick=${check}>Check for updates</button>
      <span class="spacer"></span>
      <button disabled=${busy || !info} onClick=${() => info && run({ type: 'moveDictionary', id: info.id, by: -1 })}>Up</button>
      <button disabled=${busy || !info} onClick=${() => info && run({ type: 'moveDictionary', id: info.id, by: 1 })}>Down</button>
      <button disabled=${busy || !info} onClick=${remove}>Delete</button>
    </div>
    ${busy && html`<progress class="progress" value=${work.progress ?? undefined} max="1"></progress>`}
    ${work.text && html`<p class="work">${work.text}</p>`}
    ${error && html`<p class="error">${error}</p>`}
    ${state.banner && html`
      <div class="banner"><span>${state.banner}</span>
        <button disabled=${busy} onClick=${() => offerUpdates(state.updates)}>Update…</button></div>`}
    <ul class="dictionaries" role="listbox">
      ${state.list.length === 0 && html`<li class="empty">No dictionaries yet: import Yomitan dictionaries (zip files), or the collection exported from Hiroi on the phone.</li>`}
      ${state.list.map((it) => html`
        <li role="option" aria-selected=${it.id === selected} class=${it.id === selected ? 'selected' : ''} onClick=${() => setSelected(it.id)}>
          <input type="checkbox" checked=${it.enabled} title="On or off"
            onClick=${(e) => e.stopPropagation()}
            onChange=${(e) => run({ type: 'setEnabled', id: it.id, enabled: e.target.checked })} />
          <div>
            <div class="dictionary-title">${it.title}</div>
            <div class="note">${it.detail}</div>
            ${it.update && html`<div class="update">↑ ${it.update}</div>`}
            ${it.problem && html`<div class="error problem">${it.problem}</div>`}
          </div>
        </li>`)}
    </ul>
    <label class="check-line">
      <input type="checkbox" checked=${state.weekly} onChange=${(e) => run({ type: 'setWeeklyCheck', on: e.target.checked })} />
      <span>Check for updates once a week<br /><span class="note">When this page opens, a week after the last check. It only asks each dictionary's update link for its latest revision (a small file); new versions are only downloaded when you choose them.</span></span>
    </label>
    <${Note}>Drop Yomitan zips or a collection on the window to import them. The collection from the phone (its Dictionaries → Export) brings all its dictionaries with their order and switches.<//>
    ${offer && html`<${UpdateDialog} list=${offer} onDone=${(ids) => { setOffer(null); if (ids) run({ type: 'installUpdates', ids }); }} />`}`;
}
