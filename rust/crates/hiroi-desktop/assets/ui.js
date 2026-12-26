// What the window's pages share: Preact and htm (vendor/htm-preact.js), the slots the web views
// of results go over, dialogs drawn in the page, a list to choose from, and the forms Rust
// describes (settings_pages.rs: a label and a control a row, each saved as it changes).
import { html, render, useState, useEffect, useRef, useCallback } from './vendor/htm-preact.js';

export { html, render, useState, useEffect, useRef, useCallback };

/** Rust's answer to `question` ({type, …}); a failure is shown as a toast-like line by the caller */
export const ask = (question) => hiroi.ask(question);

// ---- Slots ----------------------------------------------------------------------------------------

const slots = new Map();
let posting = false;

/** Tells Rust where each slot shown is now, once per frame at most */
export function postSlots() {
  if (posting) return;
  posting = true;
  requestAnimationFrame(() => {
    posting = false;
    const shown = {};
    for (const [name, element] of slots) {
      const rect = element.getBoundingClientRect();
      if (element.offsetParent === null || rect.width < 1 || rect.height < 1) continue;
      shown[name] = { left: Math.round(rect.left), top: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
    }
    hiroi.post({ type: 'slots', slots: shown });
  });
}

const observer = new ResizeObserver(postSlots);
addEventListener('resize', postSlots);

/** A place a web view of Rust's goes over (the results, the kanji page), while it's shown */
export function Slot({ name, hidden }) {
  const ref = useRef(null);
  useEffect(() => {
    const element = ref.current;
    slots.set(name, element);
    observer.observe(element);
    postSlots();
    return () => {
      slots.delete(name);
      observer.unobserve(element);
      postSlots();
    };
  }, [name]);
  useEffect(postSlots, [hidden]);
  return html`<div class="slot" ref=${ref} hidden=${hidden}></div>`;
}

// ---- Dialogs --------------------------------------------------------------------------------------

let openDialog = () => {};

/** Where dialogs are drawn: once, at the page's root */
export function Dialogs() {
  const [dialog, setDialog] = useState(null);
  const field = useRef(null);
  openDialog = setDialog;
  useEffect(() => {
    if (dialog && field.current) {
      field.current.focus();
      field.current.select();
    }
  }, [dialog]);
  if (!dialog) return null;
  const close = (value) => {
    setDialog(null);
    dialog.resolve(value);
  };
  const onKey = (e) => {
    if (e.key === 'Escape') close(null);
    if (e.key === 'Enter' && dialog.prompt) close(field.current.value.trim() || null);
  };
  return html`
    <div class="scrim" onKeyDown=${onKey}>
      <div class="dialog" role="dialog" aria-modal="true">
        ${dialog.title && html`<h2>${dialog.title}</h2>`}
        <p>${dialog.text}</p>
        ${dialog.prompt && html`<input ref=${field} type="text" value=${dialog.value} />`}
        <div class="buttons">
          ${dialog.buttons.map(([label, value], i) => html`
            <button class=${i === dialog.buttons.length - 1 ? 'default' : ''} autofocus=${!dialog.prompt && i === dialog.buttons.length - 1}
              onClick=${() => close(dialog.prompt && value ? (field.current.value.trim() || null) : value)}>${label}</button>`)}
        </div>
      </div>
    </div>`;
}

/** Asks `text`; true for OK */
export function confirm(text, ok = 'OK') {
  return new Promise((resolve) => openDialog({ text, buttons: [['Cancel', false], [ok, true]], resolve }));
}

/** Asks `text` with two answers; true for `yes`, false for `no`, null if dismissed */
export function choose(text, no, yes) {
  return new Promise((resolve) => openDialog({ text, buttons: [[no, false], [yes, true]], resolve }));
}

/** A line of text; null if cancelled or empty */
export function prompt(title, text, value = '') {
  return new Promise((resolve) => openDialog({ title, text, value, prompt: true, buttons: [['Cancel', null], ['OK', true]], resolve }));
}

/** A message with OK */
export function tell(text) {
  return new Promise((resolve) => openDialog({ text, buttons: [['OK', true]], resolve }));
}

// ---- Small parts ----------------------------------------------------------------------------------

export const Heading = ({ children }) => html`<h2 class="heading">${children}</h2>`;
export const Note = ({ children }) => html`<p class="note">${children}</p>`;

/** Items to choose one of (a ListView): `label(item)` each; `selected` is an index or -1 */
export function ListBox({ items, label, selected, onSelect, empty, tall }) {
  return html`
    <ul class=${'listbox' + (tall ? ' tall' : '')} role="listbox" tabindex="0"
      onKeyDown=${(e) => {
        if (e.key === 'ArrowDown') { onSelect(Math.min(items.length - 1, selected + 1)); e.preventDefault(); }
        if (e.key === 'ArrowUp') { onSelect(Math.max(0, selected - 1)); e.preventDefault(); }
      }}>
      ${items.length === 0 && empty && html`<li class="empty">${empty}</li>`}
      ${items.map((item, i) => html`
        <li role="option" aria-selected=${i === selected} class=${i === selected ? 'selected' : ''} onClick=${() => onSelect(i)}>${label(item)}</li>`)}
    </ul>`;
}

/** Moves item `i` of `list` by `by`; the new list and where it went, or null if it can't */
export function moved(list, i, by) {
  const j = i + by;
  if (i < 0 || j < 0 || j >= list.length) return null;
  const copy = list.slice();
  const [item] = copy.splice(i, 1);
  copy.splice(j, 0, item);
  return [copy, j];
}

// ---- Forms ----------------------------------------------------------------------------------------

/** A row's control, which saves its setting as it changes (on leaving it, for text) */
function Control({ row, save, fill }) {
  const id = `field-${row.key}`;
  switch (row.kind) {
    case 'check':
      return html`<input id=${id} type="checkbox" checked=${row.value} onChange=${(e) => save(e.target.checked)} />`;
    case 'several':
      return html`<div id=${id} class="several">
        ${row.options.map(([value, label]) => html`<label class="check">
          <input type="checkbox" checked=${row.value.includes(value)}
            onChange=${(e) => {
              const chosen = new Set(row.value);
              if (e.target.checked) chosen.add(value); else chosen.delete(value);
              row.value = row.options.map(([it]) => it).filter((it) => chosen.has(it));
              save(row.value);
            }} />${label}</label>`)}
      </div>`;
    case 'choice':
      return html`<select id=${id} value=${row.value} onChange=${(e) => save(e.target.value)}>
        ${row.options.map(([value, label]) => html`<option value=${value} selected=${value === row.value}>${label}</option>`)}
      </select>`;
    case 'number':
      return html`<input id=${id} class="number" type="number" min=${row.min} max=${row.max} value=${row.value}
        onChange=${(e) => {
          const n = Math.min(row.max, Math.max(row.min, parseInt(e.target.value, 10) || row.min));
          e.target.value = n;
          save(n);
        }} />`;
    case 'text':
      return html`<input id=${id} type="text" value=${row.value} placeholder=${row.placeholder}
        onChange=${(e) => save(e.target.value)} onKeyDown=${(e) => { if (e.key === 'Enter') e.target.blur(); }} />`;
    case 'area':
      return html`<textarea id=${id} class="code" rows=${row.rows} value=${fill[row.key] ?? row.value}
        onChange=${(e) => save(e.target.value)}></textarea>`;
    default:
      return null;
  }
}

/** A settings form of Rust's (settings_pages.rs's Form), asked for by its `section` */
export function Form({ section, children }) {
  const [form, setForm] = useState(null);
  const [error, setError] = useState(null);
  const [fill, setFill] = useState({});
  const load = useCallback(() => ask({ type: 'form', section }).then((it) => { setForm(it); setFill({}); }, (e) => setError(e.message)), [section]);
  useEffect(() => {
    load();
    return hiroi.on('form', (message) => { if (message.section === section) load(); });
  }, [section]);
  if (error) return html`<p class="error">${error}</p>`;
  if (!form) return null;
  const save = (key, value) => ask({ type: 'set', section, key, value }).then((changed) => {
    if (changed.fill.length) setFill(Object.fromEntries(changed.fill));
    if (changed.reload.includes(section)) load();
  }, (e) => setError(e.message));
  return html`
    <section class="form">
      ${form.title && html`<${Heading}>${form.title}<//>`}
      <div class="grid">
        ${form.rows.map((row) => row.kind === 'button'
          ? html`<div class="wide"><button onClick=${() => save(row.key, true)}>${row.label}</button></div>`
          : html`
            <label for=${`field-${row.key}`}>${row.label}</label>
            <div class="cell">
              <${Control} row=${row} fill=${fill} save=${(value) => save(row.key, value)} />
              ${row.help && html`<p class="note">${row.help}</p>`}
            </div>`)}
      </div>
      ${children}
      ${form.note && html`<${Note}>${form.note}<//>`}
    </section>`;
}
