// Marks: your words in Anki, synced through AnkiConnect, marked over the screen and in the
// results in the colour of the first rule they match.
import { html, useState, useEffect, ask, Form, Heading, Note } from './ui.js';

function Rules() {
  const [rules, setRules] = useState([]);
  useEffect(() => { ask({ type: 'markRules' }).then(setRules); }, []);
  const save = (next) => ask({ type: 'setMarkRules', rules: next }).then(setRules);
  const change = (i, key, value) => save(rules.map((rule, j) => (j === i ? { ...rule, [key]: value } : rule)));
  return html`
    <div class="rules">
      ${rules.map((rule, i) => html`
        <div class="rule" key=${rule.id}>
          <input type="checkbox" checked=${rule.enabled} title="On" onChange=${(e) => change(i, 'enabled', e.target.checked)} />
          <input class="name" type="text" value=${rule.name} onChange=${(e) => change(i, 'name', e.target.value)} />
          <input class="query" type="text" value=${rule.query} placeholder="Anki's search, within the one above" onChange=${(e) => change(i, 'query', e.target.value)} />
          <input type="color" value=${rule.color} onChange=${(e) => change(i, 'color', e.target.value)} />
          <button title="Remove" onClick=${() => save(rules.filter((_, j) => j !== i))}>✕</button>
        </div>`)}
      <div><button onClick=${() => save([...rules, { id: '', name: 'Rule', query: '', color: '#888888', enabled: true }])}>Add a rule</button></div>
    </div>`;
}

export function MarksPage() {
  const [state, setState] = useState('');
  const [syncing, setSyncing] = useState(false);
  useEffect(() => { ask({ type: 'marksState' }).then(setState); }, []);
  const sync = () => {
    setSyncing(true);
    setState('Asking Anki…');
    ask({ type: 'marksSync' }).then(setState, (e) => setState(e.message)).finally(() => setSyncing(false));
  };
  return html`
    <div class="buttons-row"><button disabled=${syncing} onClick=${sync}>Sync now</button><span class="state">${state}</span></div>
    <${Form} section="marks" />
    <${Heading}>Rules<//>
    <${Rules} />
    <${Note}>A word gets the colour of the first rule (top to bottom) one of its notes matches. Marks show over the screen (the overlay's ● or M) and in the results.<//>`;
}
