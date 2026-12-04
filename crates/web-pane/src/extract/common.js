// Shared by every extractor (see extract.rs, which wraps each one). It only
// reads the page the user is looking at: no element, attribute or style of
// the page is changed, nothing is clicked, no cookie, storage or token is
// read, and nothing is requested from the network.

// The browser's own error page (chrome-error://) is not a page that loaded.
if (location.protocol !== 'http:' && location.protocol !== 'https:') return { k: KIND, error: 'not-loaded' };

// Most UTF-16 units of JSON a result holds; what would go over is left out
// and the result says `cut`. extract.rs checks the same number.
const CAP = 1500000;
// Most characters of text one run collects.
const MAX_RUN = 20000;
// Longest address kept as a link.
const MAX_URL = 2048;

// Never read: code, media, form fields and the document's head.
const SKIP = new Set([
  'script', 'style', 'noscript', 'template', 'svg', 'math', 'canvas', 'iframe', 'frame', 'object',
  'embed', 'video', 'audio', 'img', 'picture', 'source', 'select', 'option', 'input', 'textarea',
  'button', 'head', 'link', 'meta', 'map', 'dialog',
]);
// Elements that start a block of their own.
const BLOCKS = new Set([
  'address', 'article', 'aside', 'blockquote', 'caption', 'center', 'dd', 'details', 'div', 'dl',
  'dt', 'fieldset', 'figcaption', 'figure', 'footer', 'form', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6',
  'header', 'hgroup', 'hr', 'li', 'main', 'nav', 'ol', 'p', 'pre', 'section', 'summary', 'table',
  'tbody', 'td', 'tfoot', 'th', 'thead', 'tr', 'ul',
]);

let used = 0;
let cut = false;

// Whether `value` still fits under CAP; counts it when it does. Once one
// does not, nothing more is added.
function fits(value) {
  if (cut) return false;
  const size = JSON.stringify(value).length + 1;
  if (used + size > CAP) {
    cut = true;
    return false;
  }
  used += size;
  return true;
}

function hidden(el) {
  if (el.hidden || el.getAttribute('aria-hidden') === 'true') return true;
  const style = window.getComputedStyle(el);
  return !style || style.display === 'none' || style.visibility === 'hidden' || style.visibility === 'collapse';
}

function squash(text) {
  return String(text).replace(/[\s ]+/g, ' ');
}

// Control characters (other than line breaks and tabs) and bidi overrides go.
function clean(text) {
  return String(text).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f‪-‮⁦-⁩]/g, '');
}

// The absolute address of a link, if it is a web page.
function address(el) {
  const raw = el.getAttribute('href');
  if (!raw) return '';
  try {
    const url = new URL(raw, document.baseURI);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return '';
    return url.href.length <= MAX_URL ? url.href : '';
  } catch (e) {
    return '';
  }
}

function hasBlockChild(el) {
  for (const child of el.children) if (BLOCKS.has(child.localName)) return true;
  return false;
}

// The visible text of a link, else what names it for a screen reader.
function linkText(el) {
  let text = squash(el.innerText || el.textContent || '').trim();
  if (!text) text = squash(el.getAttribute('aria-label') || el.getAttribute('title') || '').trim();
  if (!text) {
    const image = el.querySelector('img[alt]');
    if (image) text = squash(image.getAttribute('alt')).trim();
  }
  return clean(text).slice(0, 2000);
}

// The text and links of `nodes` (and what is inside them) as runs:
// [text] or [text, address]. A block inside starts a new line.
function runsOf(nodes) {
  const runs = [];
  let size = 0;
  const add = (text, href) => {
    if (size >= MAX_RUN) return;
    text = clean(text).slice(0, MAX_RUN - size);
    size += text.length;
    const last = runs[runs.length - 1];
    if (!href && last && last.length === 1) last[0] += text;
    else runs.push(href ? [text, href] : [text]);
  };
  const walk = (node) => {
    for (let child = node.firstChild; child; child = child.nextSibling) walkNode(child);
  };
  const walkNode = (node) => {
    if (node.nodeType === 3) {
      add(squash(node.data));
      return;
    }
    if (node.nodeType !== 1) return;
    const name = node.localName;
    if (name === 'br') {
      add('\n');
      return;
    }
    if (SKIP.has(name) || hidden(node)) return;
    if (name === 'pre') {
      // Preformatted text keeps its line breaks.
      add('\n');
      add(String(node.innerText || node.textContent || '').replace(/[^\S\n]+/g, ' '));
      add('\n');
      return;
    }
    if (name === 'a') {
      const href = address(node);
      if (href) {
        add(linkText(node), href);
        return;
      }
    }
    const block = BLOCKS.has(name);
    if (block) add('\n');
    walk(node);
    if (block) add('\n');
  };
  for (const node of nodes) walkNode(node);
  // Spaces around line breaks, and repeated breaks, go; so does the
  // space at either end.
  const tidy = [];
  for (const run of runs) {
    if (run.length === 1) run[0] = run[0].replace(/ *\n[\n ]*/g, '\n');
    else run[0] = run[0].trim();
    if (run.length === 1 && !run[0]) continue;
    tidy.push(run);
  }
  if (tidy.length && tidy[0].length === 1) tidy[0][0] = tidy[0][0].replace(/^[\s]+/, '');
  const end = tidy[tidy.length - 1];
  if (end && end.length === 1) end[0] = end[0].replace(/[\s]+$/, '');
  return tidy.filter((run) => run[0] || run.length === 2);
}

function hasText(runs) {
  return runs.some((run) => run[0].trim() || run.length === 2);
}

// The rows of a table: {h: header row, c: [runs of each cell]}. A cell
// spanning columns is followed by empty ones, so the columns line up.
function rowsOf(table) {
  const rows = [];
  for (const tr of table.rows) {
    if (hidden(tr)) continue;
    const cells = [];
    let allHeads = tr.cells.length > 0;
    for (const cell of tr.cells) {
      if (cell.localName !== 'th') allHeads = false;
      cells.push(hidden(cell) ? [] : runsOf(cell.childNodes));
      const span = Math.min(Math.max(cell.colSpan | 0, 1), 64);
      for (let i = 1; i < span; i++) cells.push([]);
    }
    if (!cells.length) continue;
    const head = (tr.parentElement && tr.parentElement.localName === 'thead') || allHeads;
    const row = { h: head ? 1 : 0, c: cells };
    if (!fits(row)) break;
    rows.push(row);
  }
  return rows;
}

function captionOf(table) {
  return table.caption ? clean(squash(table.caption.textContent)).trim().slice(0, 2000) : '';
}
