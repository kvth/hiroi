// Screen: how the screenshot is taken, the command for a shortcut, reading the screen in 3
// seconds, and pictures or saved screens (.hiroi.webp) opened to read.
import { html, useState, useEffect, ask, Note } from './ui.js';

export function ScreenPage() {
  const [screen, setScreen] = useState(null);
  useEffect(() => { ask({ type: 'screen' }).then(setScreen); }, []);
  if (!screen) return null;
  const open = async () => {
    const paths = await ask({ type: 'chooseFiles', files: 'pictures' });
    if (paths.length) ask({ type: 'open', paths });
  };
  return html`
    <section class="form">
      <div class="grid">
        <label for="screen-method">Screenshot with</label>
        <div class="cell"><select id="screen-method" onChange=${(e) => ask({ type: 'setScreenMethod', name: e.target.value })}>
          ${screen.methods.map(([name, label]) => html`<option value=${name} selected=${name === screen.method}>${label}</option>`)}
        </select></div>
        <label for="screen-command">Shortcut command</label>
        <div class="cell row"><input id="screen-command" type="text" readonly value=${screen.command} />
          <button onClick=${() => ask({ type: 'copy', text: screen.command })}>Copy</button></div>
        <span></span>
        <div class="cell"><label class="check"><input type="checkbox" checked=${screen.brief}
          onChange=${(e) => { ask({ type: 'setBrief', on: e.target.checked }); setScreen({ ...screen, brief: e.target.checked }); }} />
          Show the word under the mouse in short</label></div>
      </div>
      <div class="buttons-row">
        <button onClick=${() => ask({ type: 'captureSoon' })}>Read the screen in 3 seconds</button>
        <button onClick=${open}>Open a picture…</button>
      </div>
      <${Note}>Hiroi reads the screen with OCR (no accessibility on Linux). Give it a shortcut: in KDE, System Settings → Keyboard → Shortcuts → Add New → Command or Script, with the command above; in GNOME, Settings → Keyboard → Custom Shortcuts. Hiroi keeps running in the background after its window is closed, so the screen is read at once.<//>
      <${Note}>Over the screen: click a word to look it up, rest the mouse on one to see it in short, drag over text to read that area again, ← and → for the next word (on into the next block), J to join the blocks clicked next onto the one in the results, T to translate the block, Shift+T every block over it (a right click just one), the wheel to zoom in (a drag outside the blocks then moves the picture), R to read again, Esc or a right click outside the blocks to close. Open a picture reads a PNG, JPEG or WebP, or shows a screen saved on the phone (.hiroi.webp) with what Hiroi read on it.<//>
    </section>`;
}
