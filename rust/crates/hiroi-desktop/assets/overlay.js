// The overlay's page (overlay.rs): the picture fit into the window (or zoomed in on), and over
// it, on a canvas, what Rust says to draw ('draw': the blocks' boxes, the word looked up,
// furigana, brackets and marks, translations over the blocks, as the Kotlin app's Overlay draws
// them). A click posts 'click' in the picture's pixels, a drag 'area', a right click
// 'rightClick', the mouse resting 'hover'. The wheel, + − 0 and a double click outside the blocks
// zoom; zoomed in, a drag outside the blocks or with the middle button moves the picture, and
// Shift+drag reads an area. The results panel's frame is here ('panel'); the results themselves
// are a web view of their own, which Rust lays over #slot (posted as 'slot').
'use strict';
(() => {
  const picture = document.getElementById('picture');
  const canvas = document.getElementById('canvas');
  const g = canvas.getContext('2d');
  const panel = document.getElementById('panel');
  const slot = document.getElementById('slot');
  const brief = document.getElementById('brief');
  const menu = document.getElementById('menu');
  const DRAG = 8;
  const MARGIN = 16;
  const PANEL_WIDTH = 520;
  const PANEL_HEIGHT = 900;
  const WHEEL_ZOOM = 1.25;
  const DOUBLE_CLICK_ZOOM = 2.5;
  const MAX_ZOOM = 8;
  const REVEAL_ROOM = 60;
  const ACCENT = 'rgb(58, 95, 158)';
  const BOX_LINE = 'rgba(58, 95, 158, 0.75)';
  const BOX_FILL = 'rgba(58, 95, 158, 0.06)';
  const HIGHLIGHT = 'rgba(255, 214, 0, 0.42)';
  const HOVER = 'rgba(255, 214, 0, 0.22)';
  const BRACKET = 'rgba(58, 95, 158, 0.85)';
  // The translations' font, as Rust measures it (translated_text.rs)
  const FONT = 'sans-serif';

  let size = null; // the picture's width and height
  let fitScale = 1;
  let zoom = 1;
  let scale = 1;
  let dx = 0;
  let dy = 0;
  let frame = { blocks: [], highlight: [], hover: [], decor: [], translations: [], waiting: [], plus: [], markStyle: 'background', markOpacity: 35 };
  let state = { visible: false };
  let pressed = null;
  let dragged = null;
  let panning = false;
  let briefShown = null;

  const x = (v) => dx + v * scale;
  const y = (v) => dy + v * scale;
  const toPicture = (vx, vy) => [(vx - dx) / scale, (vy - dy) / scale];

  /** The picture fit into the window, as big as it goes, or as far zoomed in as it was */
  function layout() {
    if (!size) return;
    fitScale = Math.min(innerWidth / size.width, innerHeight / size.height);
    if (zoom <= 1) {
      zoom = 1;
      scale = fitScale;
      dx = (innerWidth - size.width * scale) / 2;
      dy = (innerHeight - size.height * scale) / 2;
    } else {
      scale = fitScale * zoom;
      clampPan();
    }
    picture.style.width = `${size.width}px`;
    picture.style.height = `${size.height}px`;
    picture.style.visibility = 'visible';
    const ratio = devicePixelRatio || 1;
    canvas.width = Math.round(innerWidth * ratio);
    canvas.height = Math.round(innerHeight * ratio);
    showView();
  }

  /** The picture where it shows, with the blocks over it */
  function showView() {
    picture.style.transform = `translate(${dx}px, ${dy}px) scale(${scale})`;
    if (state.visible) placePanel();
    if (briefShown) placeBrief();
    draw();
  }

  // ---- Zooming -------------------------------------------------------------------------------

  /** Zoomed in `factor` times more around view point (vx, vy), which stays where it is; never smaller than it fits */
  function zoomAt(factor, vx, vy) {
    if (!size) return;
    const next = Math.min(MAX_ZOOM, Math.max(1, zoom * factor));
    if (next === zoom) return;
    const [px, py] = toPicture(vx, vy);
    zoom = next;
    scale = fitScale * zoom;
    dx = vx - px * scale;
    dy = vy - py * scale;
    if (zoom <= 1) layout();
    else { clampPan(); showView(); }
    hiroi.post({ type: 'zoomed', zoom });
  }

  function pan(byX, byY) {
    if (zoom <= 1) return;
    dx += byX;
    dy += byY;
    clampPan();
    showView();
  }

  /** The picture kept over the window where it's bigger, in its middle where it's smaller */
  function clampPan() {
    const iw = size.width * scale;
    const ih = size.height * scale;
    dx = iw <= innerWidth ? (innerWidth - iw) / 2 : Math.min(0, Math.max(innerWidth - iw, dx));
    dy = ih <= innerHeight ? (innerHeight - ih) / 2 : Math.min(0, Math.max(innerHeight - ih, dy));
  }

  /** Zoomed in, the picture moved just so far that `area` (the picture's pixels) shows, with a little room */
  function reveal([l, t, r, b]) {
    if (zoom <= 1) return;
    const left = x(l);
    const right = x(r);
    const top = y(t);
    const bottom = y(b);
    let byX = 0;
    let byY = 0;
    if (left < REVEAL_ROOM) byX = REVEAL_ROOM - left;
    else if (right > innerWidth - REVEAL_ROOM) byX = innerWidth - REVEAL_ROOM - right;
    if (top < REVEAL_ROOM) byY = REVEAL_ROOM - top;
    else if (bottom > innerHeight - REVEAL_ROOM) byY = innerHeight - REVEAL_ROOM - bottom;
    if (byX !== 0 || byY !== 0) pan(byX, byY);
  }

  /** Whether view point (vx, vy) is on a block, or on a translation drawn over one */
  function blockAt(vx, vy) {
    const [px, py] = toPicture(vx, vy);
    const inside = ([l, t, r, b]) => px >= l && px < r && py >= t && py < b;
    return frame.translations.some((it) => inside(it.area)) || frame.blocks.some((block) => block.parts.some(inside));
  }

  // ---- Drawing ---------------------------------------------------------------------------------

  function roundRect(left, top, width, height, radius) {
    g.beginPath();
    if (g.roundRect) g.roundRect(left, top, width, height, radius);
    else g.rect(left, top, width, height);
  }

  function line(x1, y1, x2, y2) {
    g.beginPath();
    g.moveTo(x1, y1);
    g.lineTo(x2, y2);
    g.stroke();
  }

  function draw() {
    const ratio = devicePixelRatio || 1;
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    g.clearRect(0, 0, innerWidth, innerHeight);
    if (!size) return;
    for (const block of frame.blocks) {
      // A translation drawn over it has its own outline
      if (block.translated) continue;
      for (const [l, t, r, b] of block.parts) {
        roundRect(x(l) - 2, y(t) - 2, (r - l) * scale + 4, (b - t) * scale + 4, 3);
        g.fillStyle = BOX_FILL;
        g.fill();
        g.strokeStyle = block.selected ? ACCENT : BOX_LINE;
        g.lineWidth = block.selected ? 2 : 1.25;
        g.stroke();
      }
      // A short dashed line from each part of a joined block to the next, where they're apart
      if (block.joins.length) {
        g.setLineDash([5, 4]);
        g.strokeStyle = block.selected ? ACCENT : BOX_LINE;
        g.lineWidth = 1.5;
        for (const [x1, y1, x2, y2] of block.joins) line(x(x1), y(y1), x(x2), y(y2));
        g.setLineDash([]);
      }
    }
    for (const d of frame.decor) drawDecor(d);
    for (const w of frame.waiting) drawWaiting(w);
    for (const t of frame.translations) drawTranslation(t);
    for (const [r, t] of frame.plus) drawPlus(r, t);
    g.fillStyle = HIGHLIGHT;
    for (const [l, t, r, b] of frame.highlight) g.fillRect(x(l), y(t), (r - l) * scale, (b - t) * scale);
    g.fillStyle = HOVER;
    for (const [l, t, r, b] of frame.hover) g.fillRect(x(l), y(t), (r - l) * scale, (b - t) * scale);
    if (pressed && dragged && !panning) {
      g.setLineDash([6, 4]);
      g.strokeStyle = ACCENT;
      g.lineWidth = 1.5;
      g.fillStyle = 'rgba(58, 95, 158, 0.12)';
      const left = Math.min(pressed[0], dragged[0]);
      const top = Math.min(pressed[1], dragged[1]);
      const width = Math.abs(dragged[0] - pressed[0]);
      const height = Math.abs(dragged[1] - pressed[1]);
      g.fillRect(left, top, width, height);
      g.strokeRect(left, top, width, height);
      g.setLineDash([]);
    }
  }

  /** While joining: a + at a block's top right corner, to say a click joins it */
  function drawPlus(right, top) {
    const radius = 9;
    const cx = x(right) + 2;
    const cy = y(top) - 2;
    g.fillStyle = ACCENT;
    g.beginPath();
    g.arc(cx, cy, radius, 0, 2 * Math.PI);
    g.fill();
    g.strokeStyle = '#fff';
    g.lineWidth = 2;
    line(cx - radius / 2, cy, cx + radius / 2, cy);
    line(cx, cy - radius / 2, cx, cy + radius / 2);
  }

  /** A block whose translation is on its way: its text's background, three dots on it */
  function drawWaiting(w) {
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    for (const [l, t, r, b] of w.parts) {
      roundRect(x(l), y(t), (r - l) * scale, (b - t) * scale, 3);
      g.fillStyle = w.background;
      g.fill();
      g.fillStyle = w.ink;
      g.font = `${Math.min(24, Math.max(10, Math.min(r - l, b - t) * scale * 0.5))}px ${FONT}`;
      g.fillText('…', x((l + r) / 2), y((t + b) / 2));
    }
  }

  /** A block's translation over it, on its text's background, in its colour */
  function drawTranslation(t) {
    const [l, top, r, b] = t.area;
    const left = x(l);
    const ty = y(top);
    const w = (r - l) * scale;
    const h = (b - top) * scale;
    roundRect(left, ty, w, h, 3);
    g.fillStyle = t.background;
    g.fill();
    g.strokeStyle = t.selected ? ACCENT : BOX_LINE;
    g.lineWidth = t.selected ? 2 : 1;
    g.stroke();
    const fontSize = t.size * scale;
    const lineHeight = t.lineHeight * scale;
    g.font = `${fontSize}px ${FONT}`;
    g.fillStyle = t.ink;
    g.textBaseline = 'top';
    const first = ty + (h - t.lines.length * lineHeight) / 2;
    t.lines.forEach((text, i) => {
      const ly = first + i * lineHeight + (lineHeight - fontSize) / 2;
      if (t.centred) {
        g.textAlign = 'center';
        g.fillText(text, left + w / 2, ly);
      } else {
        g.textAlign = 'left';
        g.fillText(text, left + Math.max(2, t.size * 0.15 * scale), ly);
      }
    });
  }

  /** A colour 0xRRGGBB with an alpha */
  function argb(color, alpha) {
    return `rgba(${(color >> 16) & 0xff}, ${(color >> 8) & 0xff}, ${color & 0xff}, ${alpha})`;
  }

  function drawDecor(d) {
    const underline = frame.markStyle === 'underline';
    if (d.showMarks) {
      for (const mark of d.marks) {
        const color = argb(mark.color, underline ? 0.9 : frame.markOpacity / 100);
        for (const [l, t, r, b] of mark.lines) {
          if (underline) {
            g.strokeStyle = color;
            g.lineWidth = Math.max(2, (b - t) * scale * 0.08);
            if (d.vertical) line(x(r) + 2, y(t), x(r) + 2, y(b));
            else line(x(l), y(b) + 2, x(r), y(b) + 2);
          } else {
            g.fillStyle = color;
            roundRect(x(l) - 1, y(t) - 1, (r - l) * scale + 2, (b - t) * scale + 2, 2);
            g.fill();
          }
        }
      }
    }
    g.strokeStyle = BRACKET;
    g.lineWidth = 1.5;
    for (const lines of d.words) {
      for (const [l, t, r, b] of lines) {
        const tick = (d.vertical ? r - l : b - t) * scale * 0.18;
        g.beginPath();
        if (d.vertical) {
          const left = x(l) - 3;
          g.moveTo(left + tick, y(t) + 1);
          g.lineTo(left, y(t) + 1);
          g.lineTo(left, y(b) - 1);
          g.lineTo(left + tick, y(b) - 1);
        } else {
          const bottom = y(b) + 3;
          g.moveTo(x(l) + 1, bottom - tick);
          g.lineTo(x(l) + 1, bottom);
          g.lineTo(x(r) - 1, bottom);
          g.lineTo(x(r) - 1, bottom - tick);
        }
        g.stroke();
      }
    }
    for (const reading of d.readings) {
      const [l, t, r, b] = reading.lines[0];
      const thickness = (d.vertical ? r - l : b - t) * scale;
      const fontSize = Math.min(40 * zoom, Math.max(8, thickness * 0.42));
      g.font = `500 ${fontSize}px system-ui, "Noto Sans CJK JP", sans-serif`;
      g.lineWidth = Math.max(2, fontSize / 5);
      g.lineJoin = 'round';
      g.strokeStyle = d.halo;
      g.fillStyle = d.ink;
      g.textAlign = 'center';
      if (d.vertical) {
        // Down the column's right, a kana under the other
        g.textBaseline = 'middle';
        const cx = x(r) + fontSize * 0.65;
        const characters = Array.from(reading.text);
        let cy = y((t + b) / 2) - (characters.length * fontSize) / 2 + fontSize / 2;
        for (const c of characters) {
          g.strokeText(c, cx, cy);
          g.fillText(c, cx, cy);
          cy += fontSize;
        }
      } else {
        g.textBaseline = 'bottom';
        const cx = x((l + r) / 2);
        const by = y(t) - 1;
        // Squeezed to the kanji's width when longer, as the phone's
        const width = g.measureText(reading.text).width;
        const maxWidth = Math.max((r - l) * scale + fontSize, Math.min(width, (r - l) * scale * 1.6));
        g.strokeText(reading.text, cx, by, maxWidth);
        g.fillText(reading.text, cx, by, maxWidth);
      }
    }
  }

  // ---- The panel, the word in short, the menus ---------------------------------------------------

  /** Beside the block looked up in: on its right if there's room, else on its left, else over the far side */
  function placePanel() {
    const [l, t, r] = state.block;
    const width = Math.min(PANEL_WIDTH, innerWidth * 0.45);
    const height = Math.min(PANEL_HEIGHT, innerHeight - 2 * MARGIN);
    const left = x(l);
    const right = x(r);
    let px;
    if (right + MARGIN + width <= innerWidth - MARGIN) px = right + MARGIN;
    else if (left - MARGIN - width >= MARGIN) px = left - MARGIN - width;
    else if (left + (right - left) / 2 < innerWidth / 2) px = innerWidth - MARGIN - width;
    else px = MARGIN;
    const py = Math.min(Math.max(y(t) - 8, MARGIN), Math.max(MARGIN, innerHeight - MARGIN - height));
    panel.style.left = `${px}px`;
    panel.style.top = `${py}px`;
    panel.style.width = `${width}px`;
    panel.style.height = `${height}px`;
    postSlot();
  }

  /** Where the results' web view goes: over #slot, while it shows */
  function postSlot() {
    const visible = state.visible && !slot.hidden;
    const rect = slot.getBoundingClientRect();
    hiroi.post({
      type: 'slot',
      left: Math.round(rect.left),
      top: Math.round(rect.top),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
      visible,
    });
  }

  function showPanel() {
    panel.hidden = !state.visible;
    if (state.visible) {
      document.getElementById('panel-text').textContent = state.text;
      const translation = document.getElementById('translation');
      translation.hidden = state.translation == null;
      translation.textContent = state.translation || '';
      // A button for each further language, the first language's named beside them, and their translations under its
      const more = state.more || [];
      document.getElementById('translate').textContent = more.length ? `文A ${state.target.toUpperCase()}` : '文A';
      const buttons = document.getElementById('translate-more');
      buttons.replaceChildren(...more.map((it) => {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = `文A ${it.code.toUpperCase()}`;
        button.title = `Translate the block into ${it.name}`;
        button.classList.toggle('on', it.translation != null);
        button.addEventListener('click', (e) => {
          e.stopPropagation();
          hiroi.post({ type: 'button', name: `translateInto:${it.code}` });
        });
        return button;
      }));
      document.getElementById('more-translations').replaceChildren(...more.filter((it) => it.translation != null).map((it) => {
        const line = document.createElement('div');
        line.className = 'translation';
        line.textContent = `${it.name}: ${it.translation}`;
        return line;
      }));
      // The results or the message under the text; neither while joining, so the panel covers fewer blocks
      const message = document.getElementById('message');
      message.hidden = state.message == null || state.joining;
      message.textContent = state.message || '';
      slot.hidden = state.message != null || state.joining;
      document.getElementById('join-hint').hidden = !state.joining;
      const join = document.getElementById('join');
      join.textContent = state.joining ? '✓' : 'Join';
      join.title = state.joining ? 'Done joining (Esc)' : 'Join other blocks onto this one (J)';
      placePanel();
    } else {
      postSlot();
    }
  }

  /** The word in short under the word's line, or over it where there's no room */
  function placeBrief() {
    const [l, t, , b] = briefShown.area;
    const width = brief.offsetWidth;
    const height = brief.offsetHeight;
    const left = Math.min(Math.max(x(l), MARGIN), Math.max(MARGIN, innerWidth - MARGIN - width));
    const below = y(b) + 8;
    const top = below + height <= innerHeight - MARGIN ? below : Math.max(MARGIN, y(t) - 8 - height);
    brief.style.left = `${left}px`;
    brief.style.top = `${top}px`;
  }

  function showBrief(shown) {
    briefShown = shown;
    brief.hidden = !shown;
    if (!shown) return;
    const head = document.getElementById('brief-head');
    head.replaceChildren(...shown.head.map((piece) => {
      const span = document.createElement('span');
      span.className = piece.kind;
      span.textContent = piece.text;
      if (piece.color) span.style.color = piece.color;
      return span;
    }));
    document.getElementById('brief-text').textContent = shown.lines.join('\n');
    placeBrief();
  }

  /** A menu under `anchor`, filled by `fill(menu)`; closed by a click elsewhere or Esc (Rust's) */
  function openMenu(anchor, fill) {
    menu.replaceChildren();
    fill(menu);
    menu.hidden = false;
    const rect = anchor.getBoundingClientRect();
    menu.style.left = `${Math.max(MARGIN, Math.min(rect.left, innerWidth - MARGIN - menu.offsetWidth))}px`;
    menu.style.top = `${Math.min(rect.bottom + 4, Math.max(MARGIN, innerHeight - MARGIN - menu.offsetHeight))}px`;
    hiroi.post({ type: 'menu', open: true });
  }

  function closeMenu() {
    if (menu.hidden) return;
    menu.hidden = true;
    hiroi.post({ type: 'menu', open: false });
  }

  function element(tag, className, text) {
    const it = document.createElement(tag);
    if (className) it.className = className;
    if (text != null) it.textContent = text;
    return it;
  }

  /** Share's menu: which text, each to Copy or a share target */
  function shareMenu(sections) {
    openMenu(document.getElementById('share'), (m) => {
      sections.forEach((section, i) => {
        m.append(element('div', 'section', section.label));
        const items = element('div', 'items');
        section.items.forEach((name, j) => {
          const button = element('button', null, name);
          button.type = 'button';
          button.addEventListener('click', (e) => {
            e.stopPropagation();
            menu.hidden = true;
            hiroi.post({ type: 'share', section: i, target: j === 0 ? null : j - 1 });
          });
          items.append(button);
        });
        m.append(items);
      });
    });
  }

  /** The profile menu: which profile the app in front uses, or a new one for it */
  function profileMenu(it) {
    openMenu(document.getElementById('profile'), (m) => {
      if (it.note) {
        m.append(element('div', 'note', it.note));
        return;
      }
      m.append(element('div', 'section', `For ${it.app}:`));
      for (const p of it.profiles) {
        const item = element('button', `item${p.checked ? ' checked' : ''}`, p.label);
        item.type = 'button';
        item.addEventListener('click', (e) => {
          e.stopPropagation();
          menu.hidden = true;
          hiroi.post({ type: 'profile', id: p.id });
        });
        m.append(item);
      }
      m.append(element('hr'));
      const item = element('button', 'item new-profile', `New profile for ${it.app}…`);
      item.type = 'button';
      item.addEventListener('click', (e) => {
        e.stopPropagation();
        item.remove();
        m.append(element('div', 'section', `New profile, a copy of ${it.copyOf}`));
        const row = element('div', 'new');
        const name = element('input');
        name.type = 'text';
        name.value = it.newName;
        const ok = element('button', null, 'OK');
        ok.type = 'button';
        const done = () => {
          const value = name.value.trim();
          if (!value) return;
          menu.hidden = true;
          hiroi.post({ type: 'newProfile', name: value });
        };
        ok.addEventListener('click', (e) => { e.stopPropagation(); done(); });
        name.addEventListener('keydown', (e) => { if (e.key === 'Enter') done(); });
        row.append(name, ok);
        m.append(row);
        name.focus();
        name.select();
      });
      m.append(item);
    });
  }

  let toastTimer = 0;

  hiroi.on('show', (message) => {
    size = { width: message.width, height: message.height };
    picture.addEventListener('load', () => {
      layout();
      hiroi.afterPaint(() => hiroi.post({ type: 'shown' }));
    }, { once: true });
    picture.src = message.picture;
  });

  hiroi.on('draw', (message) => {
    frame = message.frame;
    draw();
  });

  hiroi.on('status', (message) => {
    const status = document.getElementById('status');
    status.hidden = message.text == null;
    status.textContent = message.text || '';
  });

  hiroi.on('toast', (message) => {
    const toast = document.getElementById('toast');
    toast.textContent = message.text;
    toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { toast.hidden = true; }, 3000);
  });

  hiroi.on('panel', (message) => {
    state = message.panel;
    showPanel();
  });

  hiroi.on('toolbar', (message) => {
    for (const name of ['furigana', 'brackets', 'marks']) {
      document.getElementById(name).classList.toggle('on', message[name]);
    }
    document.getElementById('marks').disabled = !message.marksEnabled;
    const translateAll = document.getElementById('translate-all');
    translateAll.classList.toggle('on', message.translateAll);
    // LFM2's translations in the background: ✧ coming in, ✦ all there
    translateAll.dataset.badge = message.lfm2;
    translateAll.title = message.lfm2Tip || translateAll.dataset.tip;
    const profile = document.getElementById('profile');
    profile.textContent = `${message.profile} ▾`;
    profile.title = message.profileTip;
  });

  hiroi.on('brief', (message) => showBrief(message.brief));
  hiroi.on('reveal', (message) => reveal(message.area));
  hiroi.on('zoom', (message) => zoomAt(message.factor == null ? 1 / zoom : message.factor, innerWidth / 2, innerHeight / 2));
  hiroi.on('shareMenu', (message) => shareMenu(message.sections));
  hiroi.on('profileMenu', (message) => profileMenu(message.menu));
  hiroi.on('closeMenu', () => { menu.hidden = true; });

  const button = (id, name) => document.getElementById(id).addEventListener('click', (e) => {
    e.stopPropagation();
    hiroi.post({ type: 'button', name });
  });
  button('translate-all', 'translateAll');
  const translateAll = document.getElementById('translate-all');
  translateAll.dataset.tip = translateAll.title;
  // 文A held on the phone: the whole screen by LFM2
  translateAll.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopPropagation();
    hiroi.post({ type: 'button', name: 'translateAllLfm2' });
  });
  button('furigana', 'furigana');
  button('brackets', 'brackets');
  button('marks', 'marks');
  button('profile', 'profile');
  button('close', 'close');
  button('translate', 'translate');
  button('share', 'share');
  button('join', 'join');
  button('copy', 'copy');
  button('close-panel', 'closePanel');

  addEventListener('mousedown', (e) => {
    if (!menu.hidden && !menu.contains(e.target)) closeMenu();
  }, true);

  let hoverAt = null;
  let hoverFrame = 0;
  /** The mouse at view point (vx, vy), told once a frame at most */
  function hover(vx, vy) {
    hoverAt = toPicture(vx, vy);
    if (hoverFrame) return;
    hoverFrame = requestAnimationFrame(() => {
      hoverFrame = 0;
      if (hoverAt && !pressed) hiroi.post({ type: 'hover', x: hoverAt[0], y: hoverAt[1] });
    });
  }

  function hoverOut() {
    hoverAt = null;
    hiroi.post({ type: 'hoverOut' });
  }

  canvas.addEventListener('mousedown', (e) => {
    hoverOut();
    if (e.button === 2) return;
    if (e.button === 1) e.preventDefault();
    pressed = [e.clientX, e.clientY];
    dragged = null;
    // Zoomed in, a drag outside the blocks moves the picture, as does one with the middle button; Shift marks an area anyway
    panning = e.button === 1 || (zoom > 1 && !e.shiftKey && !blockAt(e.clientX, e.clientY));
  });
  canvas.addEventListener('mousemove', (e) => {
    if (!pressed) {
      hover(e.clientX, e.clientY);
      return;
    }
    if (panning) {
      const last = dragged || pressed;
      pan(e.clientX - last[0], e.clientY - last[1]);
      dragged = [e.clientX, e.clientY];
      return;
    }
    if (dragged || Math.abs(e.clientX - pressed[0]) + Math.abs(e.clientY - pressed[1]) > DRAG) {
      dragged = [e.clientX, e.clientY];
      draw();
    }
  });
  canvas.addEventListener('mouseup', (e) => {
    if (e.button === 2) {
      pressed = null;
      dragged = null;
      const [px, py] = toPicture(e.clientX, e.clientY);
      hiroi.post({ type: 'rightClick', x: px, y: py });
      return;
    }
    if (!pressed) return;
    const start = pressed;
    const end = dragged;
    const wasPanning = panning;
    pressed = null;
    dragged = null;
    panning = false;
    if (end && wasPanning) return;
    if (end) {
      const [left, top] = toPicture(Math.min(start[0], end[0]), Math.min(start[1], end[1]));
      const [right, bottom] = toPicture(Math.max(start[0], end[0]), Math.max(start[1], end[1]));
      hiroi.post({ type: 'area', left, top, right, bottom });
      draw();
    } else if (e.button !== 0) {
      // the middle button's click does nothing
    } else if (e.detail === 2 && !blockAt(e.clientX, e.clientY)) {
      zoomAt(zoom > 1 ? 1 / zoom : DOUBLE_CLICK_ZOOM, e.clientX, e.clientY);
    } else {
      const [px, py] = toPicture(e.clientX, e.clientY);
      hiroi.post({ type: 'click', x: px, y: py, scale });
    }
  });
  canvas.addEventListener('mouseleave', hoverOut);
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    if (e.deltaY === 0) return;
    hoverOut();
    zoomAt(e.deltaY < 0 ? WHEEL_ZOOM : 1 / WHEEL_ZOOM, e.clientX, e.clientY);
  }, { passive: false });
  addEventListener('contextmenu', (e) => e.preventDefault());
  addEventListener('resize', layout);

  // For the self-test: where a picture point shows, and the wheel turned there
  window.overlay = {
    viewOf: (px, py) => [x(px), y(py)],
    zoomAt,
    zoom: () => zoom,
    hover,
  };
})();
