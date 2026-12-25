// Settings: the results, Tatoeba's sentences kept here, audio and its sources, translation and
// its services, sharing, the profiles (and the apps each is for), a settings backup to or from
// the phone, and Quit.
import { html, useState, useEffect, ask, Form, Heading, Note, ListBox, moved, confirm, choose, prompt } from './ui.js';

/** The examples' status, as Rust says it (and pushes it while they're downloaded) */
function ExamplesStatus() {
  const [text, setText] = useState('');
  useEffect(() => {
    ask({ type: 'examples' }).then(setText);
    return hiroi.on('examples', (message) => setText(message.text));
  }, []);
  return html`<p class="state">${text}</p>`;
}

function AudioSources() {
  const [sources, setSources] = useState([]);
  const [types, setTypes] = useState([]);
  const [selected, setSelected] = useState(-1);
  const [type, setType] = useState('jpod101');
  const [url, setUrl] = useState('');
  useEffect(() => { ask({ type: 'audioSources' }).then((it) => { setSources(it.sources); setTypes(it.types); }); }, []);
  const save = (next, at = selected) => {
    setSources(next);
    setSelected(at);
    ask({ type: 'setAudioSources', sources: next });
  };
  const move = (by) => { const done = moved(sources, selected, by); if (done) save(...done); };
  return html`
    <p>Sources, tried in this order</p>
    <${ListBox} items=${sources} selected=${selected} onSelect=${setSelected}
      label=${(it) => [it.type, it.url].filter((s) => s).join(': ')} />
    <div class="buttons-row">
      <select value=${type} onChange=${(e) => setType(e.target.value)}>
        ${types.map((it) => html`<option value=${it} selected=${it === type}>${it}</option>`)}
      </select>
      <input class="grow" type="text" value=${url} placeholder="URL with {term} and {reading}, for custom ones" onInput=${(e) => setUrl(e.target.value)} />
      <button onClick=${() => { save([...sources, { type, url: url.trim(), key: '' }], sources.length); setUrl(''); }}>Add</button>
      <button onClick=${() => move(-1)}>Up</button>
      <button onClick=${() => move(1)}>Down</button>
      <button onClick=${() => selected >= 0 && save(sources.filter((_, i) => i !== selected), -1)}>Remove</button>
    </div>`;
}

/** The services' names, as the phone's */
const SERVICE_NAMES = {
  firefox: "Firefox's models (on this computer)",
  lfm2: 'LFM2 (on this computer, better, slower)',
  deepl: 'DeepL',
  libretranslate: 'LibreTranslate',
  custom: 'Custom URL',
};

function TranslationServices() {
  const [services, setServices] = useState([]);
  const [types, setTypes] = useState([]);
  const [selected, setSelected] = useState(-1);
  const [type, setType] = useState('deepl');
  const [url, setUrl] = useState('');
  const [key, setKey] = useState('');
  useEffect(() => { ask({ type: 'translationServices' }).then((it) => { setServices(it.services); setTypes(it.types); }); }, []);
  const save = (next, at = selected) => {
    setServices(next);
    setSelected(at);
    ask({ type: 'setTranslationServices', services: next });
  };
  const move = (by) => { const done = moved(services, selected, by); if (done) save(...done); };
  return html`
    <p>Services, tried in this order until one has a translation</p>
    <${ListBox} items=${services} selected=${selected} onSelect=${setSelected}
      label=${(it) => [SERVICE_NAMES[it.type] || it.type, it.url, it.key ? `key …${it.key.slice(-4)}` : ''].filter((s) => s).join(' · ')} />
    <div class="buttons-row">
      <select value=${type} onChange=${(e) => setType(e.target.value)}>
        ${types.map((it) => html`<option value=${it} selected=${it === type}>${SERVICE_NAMES[it] || it}</option>`)}
      </select>
      <input class="grow" type="text" value=${url} placeholder="LibreTranslate's server, or a URL with {text}, {source} and {target}" onInput=${(e) => setUrl(e.target.value)} />
      <input type="password" value=${key} placeholder="API key" onInput=${(e) => setKey(e.target.value)} />
      <button onClick=${() => { save([...services, { type, url: url.trim(), key: key.trim() }], services.length); setUrl(''); setKey(''); }}>Add</button>
      <button onClick=${() => move(-1)}>Up</button>
      <button onClick=${() => selected >= 0 && save(services.filter((_, i) => i !== selected), -1)}>Remove</button>
    </div>
    <${TranslationModels} />
    <${Note}>Firefox's models and LFM2 translate on this computer, with nothing sent anywhere, once their models are downloaded: Firefox's (about 70 MB for English, 40 MB more for another language, through English) on first use, LFM2's (230 MB) with its Download. LFM2, Liquid AI's LFM2-350M-ENJP-MT (LFM Open License), a small language model made to translate between Japanese and English, gets casual speech, slang and names right more often, but takes a moment a sentence: it translates single sentences (the results', cards', the overlay's panel and a block right clicked, even below Firefox's models), the whole screen only with a right click on the overlay's 文A. Other languages go on from English with Firefox's models.<//>`;
}

/** Firefox's models and LFM2's, each with its state and Download or Delete */
function TranslationModels() {
  const [models, setModels] = useState(null);
  useEffect(() => {
    ask({ type: 'translationModels' }).then(setModels);
    return hiroi.on('translationModels', (message) => setModels(message.models));
  }, []);
  if (!models) return null;
  const row = (engine) => {
    const model = models[engine];
    return html`
      <div class="buttons-row">
        <p class="state grow">${model.text}</p>
        <button disabled=${!model.available || model.ready || model.working} onClick=${() => ask({ type: 'downloadModel', engine })}>Download</button>
        <button disabled=${!model.ready || model.working}
          onClick=${async () => { if (await confirm('Delete the downloaded model?', 'Delete')) setModels(await ask({ type: 'deleteModel', engine }).then(() => ask({ type: 'translationModels' }))); }}>Delete</button>
      </div>`;
  };
  return html`${row('firefox')}${row('lfm2')}`;
}

/**
 * The share targets, as the phone's Sharing → Share targets: links with {text} (and {target},
 * the translation language), from the presets or your own, each with what it sends
 */
function Sharing({ toast }) {
  const [targets, setTargets] = useState([]);
  const [presets, setPresets] = useState([]);
  const [selected, setSelected] = useState(-1);
  const [preset, setPreset] = useState('');
  const [name, setName] = useState('');
  const [url, setUrl] = useState('');
  const [template, setTemplate] = useState('{text}');
  useEffect(() => {
    ask({ type: 'shareTargets' }).then((it) => { setTargets(it.targets); setPresets(it.presets); setPreset(it.presets[0]?.name || ''); });
  }, []);
  const save = (next, at = selected) => {
    setTargets(next);
    setSelected(at);
    ask({ type: 'setShareTargets', targets: next });
  };
  const select = (i) => {
    setSelected(i);
    const item = targets[i];
    if (!item) return;
    setName(item.name);
    setUrl(item.url);
    setTemplate(item.template);
  };
  const valid = () => {
    if (!name.trim() || !url.includes('{text}')) { toast('A name, and a link with {text} in it'); return false; }
    return true;
  };
  const own = () => ({ type: 'url', name: name.trim(), url: url.trim(), template: template.trim() ? template : '{text}', action: '' });
  const move = (by) => { const done = moved(targets, selected, by); if (done) save(...done); };
  return html`
    <${Heading}>Sharing<//>
    <${Note}>Where Share in the overlay's results sends the word, its sentence, the block or its translation, besides Copy: links opened in the browser.<//>
    <${ListBox} items=${targets} selected=${selected} onSelect=${select}
      label=${(it) => it.type !== 'url' ? `${it.name}  (an app on the phone; not here)` : `${it.name} · ${it.url}`} />
    <div class="buttons-row">
      <select value=${preset} onChange=${(e) => setPreset(e.target.value)}>
        ${presets.map((it) => html`<option value=${it.name} selected=${it.name === preset}>${it.name}</option>`)}
      </select>
      <button onClick=${() => { const it = presets.find((p) => p.name === preset); if (it) save([...targets, it], targets.length); }}>Add</button>
      <button onClick=${() => move(-1)}>Up</button>
      <button onClick=${() => selected >= 0 && save(targets.filter((_, i) => i !== selected), -1)}>Remove</button>
    </div>
    <div class="buttons-row">
      <input type="text" value=${name} placeholder="Name" size="10" onInput=${(e) => setName(e.target.value)} />
      <input class="grow" type="text" value=${url} placeholder="A link with {text}, e.g. https://example.com/?q={text}" onInput=${(e) => setUrl(e.target.value)} />
      <button onClick=${() => valid() && save([...targets, own()], targets.length)}>Add as new</button>
      <button onClick=${() => selected >= 0 && valid() && save(targets.map((it, i) => (i === selected ? own() : it)))}>Change</button>
    </div>
    <div class="buttons-row">
      <span>Sends</span>
      <input class="grow" type="text" value=${template} placeholder="What's sent: {text}, and {language}" onInput=${(e) => setTemplate(e.target.value)} />
    </div>`;
}

/**
 * The apps a profile is for, ticked: those it has, then those Hiroi was opened over lately, and
 * one typed in. An app already in another profile says which; ticking it moves it.
 */
function AppsDialog({ profile, onDone }) {
  const [apps, setApps] = useState(null);
  const [typed, setTyped] = useState('');
  useEffect(() => { ask({ type: 'profileApps', id: profile.id }).then((it) => setApps(it.apps)); }, [profile.id]);
  if (!apps) return null;
  const tick = (i, on) => setApps(apps.map((it, j) => (j === i ? { ...it, ticked: on } : it)));
  const add = () => {
    const app = typed.trim().toLowerCase().replace(/\.desktop$/, '');
    if (app && !apps.some((it) => it.app === app)) setApps([...apps, { app, ticked: true, elsewhere: null }]);
    setTyped('');
  };
  const ok = async () => onDone(await ask({ type: 'setProfileApps', id: profile.id, apps: apps.filter((it) => it.ticked).map((it) => it.app) }));
  return html`
    <div class="scrim" onKeyDown=${(e) => { if (e.key === 'Escape') onDone(null); }}>
      <div class="dialog" role="dialog" aria-modal="true">
        <h2>Apps for ${profile.name}</h2>
        <p class="note">${apps.length ? `The apps that use ${profile.name}; the ones Hiroi was opened over lately are listed too.` : "Open Hiroi over an app first (the shortcut), and it's listed here."}</p>
        <div class="apps">
          ${apps.map((it, i) => html`
            <label class="check-line"><input type="checkbox" checked=${it.ticked} onChange=${(e) => tick(i, e.target.checked)} />
              ${it.app}${it.elsewhere ? `  (in ${it.elsewhere})` : ''}</label>`)}
        </div>
        <div class="buttons-row">
          <input class="grow" type="text" value=${typed} placeholder="An app's desktop file or window class, e.g. org.kde.okular"
            onInput=${(e) => setTyped(e.target.value)} onKeyDown=${(e) => { if (e.key === 'Enter') add(); }} />
          <button onClick=${add}>Add</button>
        </div>
        <div class="buttons">
          <button onClick=${() => onDone(null)}>Cancel</button>
          <button class="default" onClick=${ok}>OK</button>
        </div>
      </div>
    </div>`;
}

function Profiles() {
  const [profiles, setProfiles] = useState([]);
  const [selected, setSelected] = useState(-1);
  const [choosingApps, setChoosingApps] = useState(null);
  useEffect(() => { ask({ type: 'profiles' }).then(setProfiles); }, []);
  const profile = profiles[selected];
  const add = async () => {
    const name = await prompt('New profile', 'A copy of the profile in use, by this name:');
    if (name) setProfiles(await ask({ type: 'addProfile', name }));
  };
  const rename = async () => {
    if (!profile) return;
    const name = await prompt('Rename', `${profile.name}'s new name:`, profile.name);
    if (name) setProfiles(await ask({ type: 'renameProfile', id: profile.id, name }));
  };
  const remove = async () => {
    if (profile && await confirm(`Remove the profile ${profile.name} and its settings?`, 'Remove')) {
      setProfiles(await ask({ type: 'removeProfile', id: profile.id }));
      setSelected(-1);
    }
  };
  return html`
    <${Heading}>Profiles<//>
    <${ListBox} items=${profiles} selected=${selected} onSelect=${setSelected}
      label=${(it) => it.name + (it.inUse ? '  (in use)' : '') + (it.apps.length ? `  · ${it.apps.join(', ')}` : '')} />
    <div class="buttons-row">
      <button disabled=${!profile} onClick=${() => profile && ask({ type: 'useProfile', id: profile.id })}>Use</button>
      <button onClick=${add}>Add a copy</button>
      <button disabled=${!profile} onClick=${rename}>Rename</button>
      <button disabled=${!profile} onClick=${() => profile && setChoosingApps(profile)}>Apps…</button>
      <button disabled=${!profile} onClick=${remove}>Remove</button>
    </div>
    <${Note}>Each profile has its own settings, dictionaries' order and switches, and words from Anki. The overlay uses the profile of the app whose window was in front (Apps…, or the overlay's profile menu), every other app the one in use, as do these pages. Hiroi tells the app on KDE, Sway, Hyprland and X11, not on GNOME's Wayland.<//>
    ${choosingApps && html`<${AppsDialog} profile=${choosingApps} onDone=${(list) => { setChoosingApps(null); if (list) setProfiles(list); }} />`}`;
}

function Backup() {
  const [result, setResult] = useState('');
  const importBackup = async () => {
    const [path] = await ask({ type: 'chooseFiles', files: 'backupIn' });
    if (!path) return;
    setResult('Importing…');
    setResult(await ask({ type: 'importBackup', path }));
  };
  const exportBackup = async () => {
    const [path] = await ask({ type: 'chooseFiles', files: 'backupOut' });
    if (!path) return;
    const keys = await choose("With the API keys (AnkiConnect's, DeepL's…)? Leave them out of a file you share.", 'No', 'Yes');
    if (keys === null) return;
    setResult('Exporting…');
    setResult(await ask({ type: 'exportBackup', path, keys }));
  };
  return html`
    <${Heading}>Settings backup<//>
    <div class="buttons-row">
      <button onClick=${importBackup}>Import a backup from the phone…</button>
      <button onClick=${exportBackup}>Export a backup…</button>
    </div>
    <${Note}>From the phone: Settings backup → Export, then copy the zip here; Export a backup writes one for the phone. A backup has every profile's settings: Anki's card format, the dictionaries' order and switches, audio, translation (online services only here), and the comments and lookups. Dictionaries themselves come with the collection (Dictionaries → Export the collection on the phone).<//>
    ${result && html`<p class="state">${result}</p>`}`;
}

export function SettingsPage() {
  const [about, setAbout] = useState('');
  useEffect(() => { ask({ type: 'about' }).then(setAbout); }, []);
  return html`
    <${Form} section="results" />
    <${Form} section="examples"><${ExamplesStatus} /><//>
    <${Form} section="audio"><${AudioSources} /><//>
    <${Form} section="translation"><${TranslationServices} /><//>
    <section class="form"><${Sharing} toast=${(text) => hiroi.post({ type: 'toast', text })} /></section>
    <${Profiles} />
    <${Backup} />
    <p class="note about">${about}</p>
    <div class="buttons-row"><button onClick=${() => ask({ type: 'quit' })}>Quit Hiroi</button></div>`;
}
