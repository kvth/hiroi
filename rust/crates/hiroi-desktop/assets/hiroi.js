// The bridge between a page and Hiroi (Rust): hiroi.post(message) hands Rust a message,
// hiroi.ask(question) asks it something and gives a promise of the answer, and Rust calls
// hiroi.receive(message), which goes to the handlers registered with hiroi.on(type, f).
// Messages are objects with a type, sent as JSON.
'use strict';
document.documentElement.classList.toggle('dark', new URLSearchParams(location.search).get('theme') === 'dark');
window.hiroi = {
  handlers: {},

  post(message) {
    window.webkit.messageHandlers.hiroi.postMessage(JSON.stringify(message));
  },

  /** Rust's answer to `question`: a promise of its value, rejected with an Error saying why */
  async ask(question) {
    const answer = JSON.parse(await window.webkit.messageHandlers.hiroiAsk.postMessage(JSON.stringify(question)));
    if ('error' in answer) throw new Error(answer.error);
    return answer.ok;
  },

  /** Calls handler with each message of `type` Rust sends; returns what stops that */
  on(type, handler) {
    (this.handlers[type] = this.handlers[type] || []).push(handler);
    return () => { this.handlers[type] = this.handlers[type].filter((it) => it !== handler); };
  },

  receive(message) {
    const handlers = this.handlers[message.type];
    if (handlers && handlers.length) handlers.forEach((handler) => handler(message));
    else console.warn('No handler for', message.type);
  },

  /** Calls f once what the page shows now has been painted */
  afterPaint(f) {
    requestAnimationFrame(() => requestAnimationFrame(f));
  },
};

addEventListener('load', () => {
  hiroi.post({ type: 'ready' });
  hiroi.afterPaint(() => hiroi.post({ type: 'painted' }));
});
