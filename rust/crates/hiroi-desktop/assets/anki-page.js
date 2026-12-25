// Anki: AnkiConnect's address and key, the deck, note type, tags and fields of the card format
// (Save keeps them), then the card format's other options (duplicates, screenshots, audio,
// Yomitan's templates; a form of Rust's, each saved as it changes).
import { html, useState, useEffect, ask, Form, Heading, Note } from './ui.js';

export function AnkiPage() {
  const [anki, setAnki] = useState(null);
  const [decks, setDecks] = useState([]);
  const [models, setModels] = useState([]);
  const [state, setState] = useState('');
  const [fields, setFields] = useState([]);

  const connect = (from) => {
    setState('Asking Anki…');
    ask({ type: 'ankiConnect', url: from.url, key: from.key }).then((answer) => {
      setState(answer.state);
      setDecks(answer.decks);
      setModels(answer.models);
    }, (e) => setState(e.message));
  };

  useEffect(() => {
    ask({ type: 'anki' }).then((it) => {
      setAnki(it);
      setFields(it.fields);
      connect(it);
    });
  }, []);
  if (!anki) return null;

  const change = (key) => (e) => setAnki({ ...anki, [key]: e.target.value });
  const chooseModel = (e) => {
    const model = e.target.value;
    setAnki({ ...anki, model });
    const current = Object.fromEntries(fields);
    ask({ type: 'ankiFields', model, current }).then(setFields);
  };
  const save = () => ask({
    type: 'ankiSave', url: anki.url, key: anki.key, deck: anki.deck, model: anki.model, tags: anki.tags, fields: Object.fromEntries(fields),
  });
  const modelOptions = models.includes(anki.model) || !anki.model ? models : [anki.model, ...models];

  return html`
    <section class="form">
      <div class="grid">
        <label for="anki-url">AnkiConnect</label>
        <div class="cell row"><input id="anki-url" type="text" value=${anki.url} onInput=${change('url')} />
          <button onClick=${() => connect(anki)}>Connect</button></div>
        <label for="anki-key">API key</label>
        <div class="cell"><input id="anki-key" type="password" value=${anki.key} placeholder="If AnkiConnect asks for one" onInput=${change('key')} /></div>
        <span></span><div class="cell"><p class="state">${state}</p></div>
        <label for="anki-deck">Deck</label>
        <div class="cell"><input id="anki-deck" type="text" list="anki-decks" value=${anki.deck} onInput=${change('deck')} />
          <datalist id="anki-decks">${decks.map((deck) => html`<option value=${deck} />`)}</datalist></div>
        <label for="anki-model">Note type</label>
        <div class="cell"><select id="anki-model" value=${anki.model} onChange=${chooseModel}>
          ${!anki.model && html`<option value="" selected>—</option>`}
          ${modelOptions.map((model) => html`<option value=${model} selected=${model === anki.model}>${model}</option>`)}
        </select></div>
        <label for="anki-tags">Tags</label>
        <div class="cell"><input id="anki-tags" type="text" value=${anki.tags} onInput=${change('tags')} /></div>
      </div>
      <${Heading}>Fields<//>
      <div class="grid">
        ${fields.map(([name, value], i) => html`
          <label for=${'anki-field-' + i}>${name}</label>
          <div class="cell"><input id=${'anki-field-' + i} type="text" value=${value} placeholder="Markers such as {expression}, {reading}, {glossary}, {sentence}"
            onInput=${(e) => setFields(fields.map((it, j) => (j === i ? [it[0], e.target.value] : it)))} /></div>`)}
      </div>
      <div class="buttons-row"><button class="default" onClick=${save}>Save</button></div>
      <${Note}>Cards go to Anki on this computer through AnkiConnect. The card format made in Hiroi on the phone (its templates, screenshots, duplicates…) comes with a settings backup: Settings → Import a backup from the phone.<//>
    </section>
    <${Form} section="cardFormat" />`;
}
