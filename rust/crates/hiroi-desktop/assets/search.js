// Search: Japanese, romaji or a meaning, searched as it's typed (120 ms after the last key), the
// results (core's results page, a web view of Rust's over the slot) or a message in their place;
// ← (or Alt+←, the mouse's back button: Rust's) goes back through the searches.
import { html, useState, useEffect, useRef, Slot } from './ui.js';

export function SearchPage({ shown }) {
  const field = useRef(null);
  const [message, setMessage] = useState(null);
  const timer = useRef(0);

  const search = (text) => hiroi.post({ type: 'search', text });

  useEffect(() => {
    const offs = [
      // hiroi --search: as if typed
      hiroi.on('search', ({ text }) => {
        field.current.value = text;
        field.current.focus();
        clearTimeout(timer.current);
        search(text);
      }),
      // Back or a tile: the box says what's shown, not searched again
      hiroi.on('searchText', ({ text }) => { field.current.value = text; }),
      hiroi.on('searchMessage', ({ text }) => setMessage(text)),
    ];
    return () => offs.forEach((off) => off());
  }, []);

  useEffect(() => { if (shown) field.current.focus(); }, [shown]);

  const typed = () => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => search(field.current.value), 120);
  };

  return html`
    <div class="search-bar">
      <button class="back" title="Back (Alt+←)" onClick=${() => hiroi.post({ type: 'back' })}>←</button>
      <input id="search" ref=${field} type="text" placeholder="Search: Japanese, romaji or a meaning" autocomplete="off" spellcheck="false"
        onInput=${typed}
        onKeyDown=${(e) => { if (e.key === 'Escape') { field.current.value = ''; typed(); } }} />
    </div>
    ${message != null && html`<p class="panel-message">${message}</p>`}
    <${Slot} name="search" hidden=${message != null} />`;
}
