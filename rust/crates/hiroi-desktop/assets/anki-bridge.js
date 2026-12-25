// What Yomitan's hiroi-anki.js calls back (as the phone's HiroiAnkiBridge): once it's loaded, and
// with each call's answer (its JSON: {result} or {error}); both go to Rust (anki_templates.rs).
'use strict';
window.HiroiAnkiBridge = {
  ready() {
    window.webkit.messageHandlers.hiroi.postMessage(JSON.stringify({ type: 'ready' }));
  },
  done(id, json) {
    window.webkit.messageHandlers.hiroi.postMessage(JSON.stringify({ type: 'done', id: Number(id), json }));
  },
};
