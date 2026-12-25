// Kanji: core's kanji page (the JLPT levels' grid or list, the search by radicals; a web view of
// Rust's over the left slot) and a kanji's card (the results, over the right one), as the Kotlin
// app's KanjiPane split in two.
import { html, useState, useEffect, ask, Slot } from './ui.js';

export function KanjiPage() {
  const [tab, setTab] = useState(null);
  useEffect(() => { ask({ type: 'kanji' }).then(setTab, () => setTab('jlpt')); }, []);
  const choose = (name) => {
    setTab(name);
    hiroi.post({ type: 'kanjiTab', tab: name });
  };
  if (!tab) return null;
  return html`
    <div class="split">
      <div class="side">
        <nav class="subtabs">
          ${[['jlpt', 'JLPT'], ['radicals', 'Radicals']].map(([name, label]) => html`
            <button class=${tab === name ? 'on' : ''} onClick=${() => choose(name)}>${label}</button>`)}
        </nav>
        <${Slot} name="kanjiPage" />
      </div>
      <div class="side card">
        <${Slot} name="kanjiResults" />
      </div>
    </div>`;
}
