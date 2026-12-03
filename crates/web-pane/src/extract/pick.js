// Pick similar items: the user points at one item of a list on the page.
// While choosing, the item under the pointer is outlined, and so are the
// items like it (the siblings with the same tag and a class in common).
// A click picks them; Escape (or the host's cancel) ends with null. The
// click is stopped before the page sees it, so nothing on the page is
// pressed or followed. The outline is one element of this script's own,
// drawn over the page and removed when picking ends; the page's own
// elements are not changed.

const KEY = '__webPaneExtractPick';
const ACCENT = '249, 115, 22';
// Most boxes drawn at once (the items on screen).
const MAX_BOXES = 400;
// Most lines kept of one item, and characters of each.
const MAX_LINES = 40;
const MAX_LINE = 2000;

const earlier = window[KEY];
if (typeof earlier === 'function') {
  try {
    earlier();
  } catch (e) {}
}

return new Promise((resolve) => {
  const host = document.createElement('web-pane-pick');
  const pin = (el, styles) => {
    for (const name in styles) el.style.setProperty(name, styles[name], 'important');
  };
  pin(host, {
    position: 'fixed', left: '0', top: '0', width: '0', height: '0', margin: '0', padding: '0',
    border: '0', display: 'block', 'z-index': '2147483647', 'pointer-events': 'none',
  });
  let layer;
  try {
    layer = host.attachShadow({ mode: 'closed' });
  } catch (e) {
    layer = host;
  }
  const label = document.createElement('div');
  label.style.cssText =
    'position:fixed;left:12px;top:12px;max-width:80vw;padding:4px 10px;border-radius:6px;' +
    'background:#1f1f1f;color:#fff;font:12px/1.5 system-ui,sans-serif;white-space:nowrap;' +
    'overflow:hidden;text-overflow:ellipsis;box-shadow:0 2px 8px rgba(0,0,0,.3);pointer-events:none;';
  label.textContent = 'Point at one item of a list, then click it. Esc cancels.';
  layer.appendChild(label);
  const boxes = [];
  const box = (index) => {
    while (boxes.length <= index) {
      const el = document.createElement('div');
      layer.insertBefore(el, label);
      boxes.push(el);
    }
    return boxes[index];
  };
  (document.documentElement || document.body).appendChild(host);

  const up = (el) => el.parentElement || (el.parentNode && el.parentNode.host) || null;
  const like = (a, b) => {
    if (a.localName !== b.localName) return false;
    if (!a.classList.length && !b.classList.length) return true;
    for (const name of a.classList) if (b.classList.contains(name)) return true;
    return false;
  };
  // The repeating items `start` belongs to: of its ancestors, the one with
  // the most siblings like it (the outer one when as many).
  const similar = (start) => {
    let best = null;
    for (let el = start; el && el.nodeType === 1; el = up(el)) {
      if (el === document.body || el === document.documentElement || el === host) break;
      const parent = el.parentElement || el.parentNode;
      if (!parent || !parent.children) break;
      const items = [];
      for (const sibling of parent.children) {
        if (like(sibling, el) && sibling.getClientRects().length) items.push(sibling);
      }
      if (items.length >= 2 && (!best || items.length >= best.items.length)) best = { item: el, items: items };
    }
    return best;
  };

  let target = null;
  let shownFor = null;
  let found = null;
  let frame = 0;
  const draw = () => {
    frame = 0;
    if (target !== shownFor) {
      shownFor = target;
      found = target ? similar(target) : null;
    }
    let drawn = 0;
    if (found) {
      for (const item of found.items) {
        if (drawn >= MAX_BOXES) break;
        const r = item.getBoundingClientRect();
        if (r.bottom < 0 || r.top > window.innerHeight || r.width <= 0 || r.height <= 0) continue;
        const main = item === found.item;
        box(drawn++).style.cssText =
          `position:fixed;box-sizing:border-box;pointer-events:none;border-radius:3px;display:block;` +
          `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px;` +
          `border:${main ? 2 : 1}px ${main ? 'solid' : 'dashed'} rgb(${ACCENT});` +
          `background:rgba(${ACCENT},${main ? 0.14 : 0.05});`;
      }
      const r = found.item.getBoundingClientRect();
      label.style.left = `${Math.max(4, Math.min(r.left, window.innerWidth - 260))}px`;
      label.style.top = `${r.top > 34 ? r.top - 30 : Math.min(r.bottom + 6, window.innerHeight - 30)}px`;
      label.textContent = `${found.items.length} similar items. Click to pick them, Esc cancels.`;
    } else {
      label.style.left = '12px';
      label.style.top = '12px';
      label.textContent = 'Point at one item of a list, then click it. Esc cancels.';
    }
    for (let i = drawn; i < boxes.length; i++) boxes[i].style.display = 'none';
  };
  const schedule = () => {
    if (!frame) frame = window.requestAnimationFrame(draw);
  };
  const targetOf = (event) => {
    const path = event.composedPath ? event.composedPath() : [];
    let el = path.length ? path[0] : event.target;
    if (el && el.nodeType !== 1) el = el.parentElement;
    return el && el.nodeType === 1 ? el : null;
  };

  const items = (list) => {
    const out = [];
    for (const item of list) {
      const lines = [];
      for (const raw of String(item.innerText || '').split('\n')) {
        const line = clean(squash(raw)).trim().slice(0, MAX_LINE);
        if (line && line !== lines[lines.length - 1]) lines.push(line);
        if (lines.length >= MAX_LINES) break;
      }
      // The item's first link with text (an icon link, such as a vote
      // arrow, comes before the title on many lists), else its first.
      const links = item.matches('a[href]') ? [item] : [...item.querySelectorAll('a[href]')];
      const link = links.find((a) => String(a.innerText || '').trim() && address(a)) || links.find(address);
      const entry = {
        s: lines,
        h: link ? address(link) : '',
        t: link ? clean(squash(link.innerText || '')).trim().slice(0, MAX_LINE) : '',
      };
      if (!lines.length && !entry.h) continue;
      if (!fits(entry)) break;
      out.push(entry);
    }
    return { k: KIND, i: out, cut: cut };
  };

  const stop = (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const listeners = {
    mousemove: (event) => {
      target = targetOf(event);
      schedule();
    },
    scroll: schedule,
    resize: schedule,
    click: (event) => {
      stop(event);
      const picked = similar(targetOf(event));
      if (picked) finish(items(picked.items));
    },
    keydown: (event) => {
      if (event.key === 'Escape') {
        stop(event);
        finish(null);
      }
    },
  };
  for (const type of ['mousedown', 'mouseup', 'pointerdown', 'pointerup', 'auxclick', 'dblclick', 'contextmenu']) {
    listeners[type] = stop;
  }
  let done = false;
  function finish(value) {
    if (done) return;
    done = true;
    for (const type in listeners) window.removeEventListener(type, listeners[type], true);
    if (frame) window.cancelAnimationFrame(frame);
    host.remove();
    try {
      delete window[KEY];
    } catch (e) {}
    resolve(value);
  }
  for (const type in listeners) window.addEventListener(type, listeners[type], true);
  Object.defineProperty(window, KEY, { value: () => finish(null), configurable: true, writable: true });
});
