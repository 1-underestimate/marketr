// The article of the page as blocks, chosen the way reader modes choose it:
// the element whose paragraphs hold the most text, leaving out navigation,
// footers, asides, forms and hidden elements.

// Never part of the article.
const NOT_CONTENT = 'nav, footer, aside, form, [role="navigation"], [role="complementary"], ' +
  '[role="contentinfo"], [role="search"], [role="dialog"], [aria-modal="true"]';
// Classes and ids of what sits around an article rather than in it.
const UNLIKELY = /(^|[-_\s])(share|sharing|social|comments?|related|promo|advert|ads|sponsor(ed)?|newsletter|cookies?|subscribe|popup|modal|breadcrumbs?)([-_\s]|$)/i;
// Least text an article has, in characters.
const MIN_ARTICLE = 140;

function unlikely(el) {
  const cls = typeof el.className === 'string' ? el.className : (el.getAttribute('class') || '');
  return UNLIKELY.test(el.id || '') || UNLIKELY.test(cls);
}

function textLength(el) {
  return squash(el.textContent || '').trim().length;
}

// The element holding the article, or null.
function findRoot() {
  const skipped = new Map();
  const outside = (el) => {
    for (let at = el; at && at !== document.body; at = at.parentElement) {
      let skip = skipped.get(at);
      if (skip === undefined) {
        skip = at.matches(NOT_CONTENT) || unlikely(at);
        skipped.set(at, skip);
      }
      if (skip) return true;
    }
    return false;
  };
  const credit = new Map();
  const give = (el, score) => {
    if (el && el !== document.documentElement) credit.set(el, (credit.get(el) || 0) + score);
  };
  const body = document.body;
  if (!body) return null;
  for (const el of body.querySelectorAll('p, pre, div')) {
    if (el.localName === 'div' && (hasBlockChild(el) || el.querySelector('script, style'))) continue;
    const text = squash(el.textContent || '').trim();
    if (text.length < 25 || !el.getClientRects().length || outside(el)) continue;
    const commas = (text.match(/[,、，]/g) || []).length;
    const score = 1 + Math.min(text.length, 3000) / 100 + Math.min(commas, 10);
    give(el.parentElement, score);
    if (el.parentElement) give(el.parentElement.parentElement, score / 2);
  }
  // Among the best few, less text in links is better: a list of links is
  // not an article.
  const top = [...credit].sort((a, b) => b[1] - a[1]).slice(0, 5);
  let best = null;
  let bestScore = 0;
  for (const [el, score] of top) {
    const length = textLength(el) || 1;
    let linked = 0;
    for (const a of el.querySelectorAll('a')) linked += squash(a.textContent || '').trim().length;
    const weighed = score * (1 - Math.min(linked / length, 1));
    if (weighed > bestScore) {
      best = el;
      bestScore = weighed;
    }
  }
  if (best && textLength(best) >= MIN_ARTICLE) return best;
  const marked = document.querySelector('article, main, [role="main"]');
  return marked && textLength(marked) >= MIN_ARTICLE ? marked : null;
}

const blocks = [];
function emit(block) {
  if (fits(block)) blocks.push(block);
}

// The children of `el`: text and inline elements next to each other make
// a paragraph; each block element is read on its own.
function container(el, ctx) {
  let group = [];
  const flush = () => {
    if (!group.length) return;
    const runs = runsOf(group);
    group = [];
    if (hasText(runs)) emit({ t: 'p', x: runs, q: ctx.q });
  };
  for (let child = el.firstChild; child && !cut; child = child.nextSibling) {
    if (child.nodeType === 3) {
      group.push(child);
      continue;
    }
    if (child.nodeType !== 1) continue;
    if (!BLOCKS.has(child.localName)) {
      if (!SKIP.has(child.localName)) group.push(child);
      continue;
    }
    flush();
    block(child, ctx);
  }
  flush();
}

function block(el, ctx) {
  const name = el.localName;
  if (SKIP.has(name) || hidden(el) || el.matches(NOT_CONTENT) || unlikely(el)) return;
  if (name === 'header' && el.querySelector('nav')) return;
  if (/^h[1-6]$/.test(name)) {
    const runs = runsOf(el.childNodes);
    if (hasText(runs)) emit({ t: 'h', l: Number(name[1]), x: runs, q: ctx.q });
    return;
  }
  if (name === 'pre') {
    const code = clean(el.innerText || el.textContent || '').slice(0, MAX_RUN * 5);
    if (code.trim()) emit({ t: 'pre', s: code, q: ctx.q });
    return;
  }
  if (name === 'ul' || name === 'ol') {
    list(el, ctx, name === 'ol');
    return;
  }
  if (name === 'li') {
    item(el, ctx, false, ctx.d + 1);
    return;
  }
  if (name === 'table') {
    const caption = captionOf(el);
    const rows = rowsOf(el);
    // The rows were counted as they were read.
    if (rows.length) blocks.push({ t: 'table', cap: caption, r: rows, q: ctx.q });
    return;
  }
  if (name === 'blockquote') {
    container(el, Object.assign({}, ctx, { q: 1 }));
    return;
  }
  if (name === 'hr' || name === 'caption') return;
  if (name === 'p' || !hasBlockChild(el)) {
    const runs = runsOf(el.childNodes);
    if (hasText(runs)) emit({ t: 'p', x: runs, q: ctx.q });
    return;
  }
  container(el, ctx);
}

function list(el, ctx, ordered) {
  const depth = ctx.d + 1;
  for (const child of el.children) {
    if (cut) return;
    if (child.localName === 'li') item(child, ctx, ordered, depth);
    else block(child, Object.assign({}, ctx, { d: depth }));
  }
}

// A list item: its own text (inline content and paragraphs) is the item;
// lists, code, tables and quotes in it follow it.
function item(li, ctx, ordered, depth) {
  if (hidden(li)) return;
  const own = [];
  const after = [];
  for (let child = li.firstChild; child; child = child.nextSibling) {
    const name = child.nodeType === 1 ? child.localName : '';
    if (name === 'ul' || name === 'ol' || name === 'pre' || name === 'table' || name === 'blockquote') after.push(child);
    else own.push(child);
  }
  const runs = runsOf(own);
  if (hasText(runs)) emit({ t: 'li', x: runs, o: ordered ? 1 : 0, d: depth, q: ctx.q });
  for (const child of after) block(child, Object.assign({}, ctx, { d: depth }));
}

const root = findRoot();
if (root) container(root, { q: 0, d: -1 });
return { k: KIND, b: blocks, cut: cut };
