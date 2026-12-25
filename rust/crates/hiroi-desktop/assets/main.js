// Hiroi's window (main_window.rs): its tabs, each a page of its own module. Every tab stays
// mounted once shown, so it keeps what it had (the Kotlin window's TabPane); the web views Rust
// lays over the slots follow the tab shown.
import { html, render, useState, useEffect, ask, Dialogs, postSlots } from './ui.js';
import { SearchPage } from './search.js';
import { KanjiPage } from './kanji.js';
import { DictionariesPage } from './dictionaries.js';
import { AnkiPage } from './anki-page.js';
import { MarksPage } from './marks.js';
import { ScreenPage } from './screen.js';
import { SettingsPage } from './settings.js';

const TABS = [
  ['search', 'Search', SearchPage],
  ['kanji', 'Kanji', KanjiPage],
  ['dictionaries', 'Dictionaries', DictionariesPage],
  ['anki', 'Anki', AnkiPage],
  ['marks', 'Marks', MarksPage],
  ['screen', 'Screen', ScreenPage],
  ['settings', 'Settings', SettingsPage],
];

function App() {
  // The tab shown, and how many times one was chosen (each is told to Rust)
  const [tab, setTab] = useState({ name: null, n: 0 });
  const [seen, setSeen] = useState(new Set());

  const show = (name) => {
    setTab((before) => ({ name, n: before.n + 1 }));
    setSeen((before) => (before.has(name) ? before : new Set([...before, name])));
  };

  useEffect(() => {
    ask({ type: 'start' }).then((start) => show(start.tab), () => show('search'));
    return hiroi.on('tab', (message) => show(message.name));
  }, []);

  // Rust hears of each tab shown once it's painted, and the slots move with it
  useEffect(() => {
    if (!tab.name) return;
    postSlots();
    hiroi.afterPaint(() => hiroi.post({ type: 'tab', name: tab.name }));
  }, [tab]);

  return html`
    <nav class="tabs" role="tablist">
      ${TABS.map(([name, label]) => html`
        <button role="tab" aria-selected=${tab.name === name} class=${tab.name === name ? 'on' : ''} onClick=${() => show(name)}>${label}</button>`)}
    </nav>
    ${TABS.map(([name, , Page]) => seen.has(name) && html`
      <main class=${'page page-' + name} hidden=${tab.name !== name} role="tabpanel">
        <${Page} shown=${tab.name === name} />
      </main>`)}
    <${Dialogs} />`;
}

render(html`<${App} />`, document.getElementById('app'));
