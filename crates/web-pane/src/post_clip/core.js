// A Clip button on every post of a social site (see post_clip.rs, which
// joins this file, the sites' files and start.js into one function, after
// the line that sets OPTIONS: {clip, ads, score}, the settings when the
// document started).
//
// This runs in an isolated world of its own, not in the page: the page's
// scripts can not see or call anything defined here, and this script sees
// the page's document but none of the page's variables. It reads the page
// and adds one element per post, in a closed shadow root: the button
// (OPTIONS.clip) and the post's engagement score (OPTIONS.score). With
// OPTIONS.ads it hides the timeline cell of a promoted post by its style,
// and does nothing else to it. It never clicks, types, scrolls, opens
// anything, follows a link, plays a video, makes a request or touches
// cookies and storage. Only a real press by the user (`isTrusted`) hands
// what the post shows to the app, through a binding that exists in this
// world only; the app answers by calling ANSWER in this world, and nowhere
// else, and asks how many promoted posts were hidden by calling HIDDEN.

// The binding the app adds to this world, and the function it answers with.
const BINDING = 'webPanePostClip';
const ANSWER = '__webPanePostClipAnswer';
// The function the app asks with how many promoted posts were hidden since
// it last asked.
const HIDDEN = '__webPanePostClipHidden';
// The element that holds a button.
const TAG = 'web-pane-post-clip';
// The app's accent.
const ACCENT = '249, 115, 22';
// Most characters of a text sent; more is cut and the press says so.
const MAX_TEXT = 25000;
const MAX_NAME = 200;
const MAX_IMAGES = 8;
const MAX_URL = 2048;
// How long a press waits for the app's answer before the button gives up.
const ANSWER_MS = 5000;
// Clicks closer together than this on one button are one press.
const PRESS_GAP_MS = 500;
// Most posts remembered as clipped, so a post the site draws again keeps
// its mark while the page lives.
const MAX_REMEMBERED = 2000;
// A button smaller than this on screen is not one the user could see.
const MIN_SIDE = 8;

// One adapter per site: {id, hosts, post (selector), bar(post),
// status(post), read(post)}. The sites' files add theirs.
const SITES = [];

// Control characters (other than line breaks and tabs) and bidi overrides go.
function clean(text) {
  return String(text).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f‪-‮⁦-⁩]/g, '');
}

function oneLine(text, max) {
  return clean(text).replace(/\s+/g, ' ').trim().slice(0, max);
}

// An `http`/`https` address as the page wrote it, made absolute; '' for
// anything else.
function webAddress(raw) {
  if (!raw) return '';
  try {
    const url = new URL(raw, document.baseURI);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return '';
    return url.href.length <= MAX_URL ? url.href : '';
  } catch (e) {
    return '';
  }
}

// The text of an element as shown: its text, an emoji picture as its
// character, a line break as one, and each link as `linkText` writes it.
// The second value says it was cut at MAX_TEXT.
function textOf(root, linkText) {
  let out = '';
  let cut = false;
  const walk = (node) => {
    for (let child = node.firstChild; child; child = child.nextSibling) {
      if (out.length > MAX_TEXT) {
        cut = true;
        return;
      }
      if (child.nodeType === 3) {
        out += child.data;
      } else if (child.nodeType === 1) {
        const name = child.localName;
        if (name === 'br') out += '\n';
        else if (name === 'img') out += child.getAttribute('alt') || '';
        else if (name === 'a') out += linkText(child);
        else if (name !== 'script' && name !== 'style' && name !== 'svg' && name !== TAG) walk(child);
      }
    }
  };
  walk(root);
  if (out.length > MAX_TEXT) {
    out = out.slice(0, MAX_TEXT);
    cut = true;
  }
  return { text: clean(out), cut: cut };
}

// A count as the page shows it ("12", "1,234", "1.2K", "3.4万"), or null.
const UNITS = { K: 1e3, k: 1e3, M: 1e6, m: 1e6, B: 1e9, '万': 1e4, '億': 1e8 };
function shownNumber(text) {
  const t = String(text || '').trim().replace(/,/g, '');
  if (!/^\d/.test(t)) return null;
  const unit = UNITS[t.slice(-1)];
  const n = unit ? Math.round(parseFloat(t) * unit) : parseInt(t, 10);
  return Number.isSafeInteger(n) ? n : null;
}

// The first count in a label ("1,234 Likes", "44643 件のいいね", "1.2万 件"),
// or null.
function labelNumber(label) {
  const found = String(label || '').match(/\d[\d,]*(?:\.\d+)?(?:[KkMB](?![A-Za-z])|[万億])?/);
  return found ? shownNumber(found[0]) : null;
}

// The engagement score of a post as the X Score extension shows it: its
// formula (calculateScore in its score.js, the owner's own work, MIT; see
// THIRD_PARTY_NOTICES.md), the weights and steps as they are there and in
// app-core's clips/score.rs. `d` is what the page shows of the post: chars
// (its text's length), likes, replies, reposts, views (0 for none),
// hasMedia, hasVideo, isVerified. null for a post without text, pictures
// or a video, which X Score does not score.
const SCORE_WEIGHTS = [
  ['replyWithEngagement', 75.0], ['reply', 13.5], ['profileClickEngagement', 12.0],
  ['conversationEngagement', 11.0], ['dwell', 10.0], ['repost', 1.0], ['favorite', 0.5], ['videoView', 0.005],
];
const SCORE_VERIFIED_BOOST = 2.0;
function engagementScore(d) {
  if (!(d.chars > 0 || d.hasMedia || d.hasVideo)) return null;
  const rate = d.views > 0 ? (d.likes + d.replies + d.reposts) / d.views : 0;
  const baseline = Math.max(d.views, 1000);
  const p = {
    favorite: Math.min(d.likes / baseline, 1),
    reply: Math.min(d.replies / baseline, 1),
    repost: Math.min(d.reposts / baseline, 1),
    replyWithEngagement: Math.min((d.replies * 0.1) / baseline, 1),
    conversationEngagement: Math.min((d.replies * 0.05) / baseline, 1),
    dwell: Math.min((d.chars / 280) * (rate * 10), 1),
    videoView: d.hasVideo ? Math.min(d.views * 0.3 / baseline, 1) : 0,
    profileClickEngagement: Math.min((d.likes * 0.02) / baseline, 1),
  };
  let score = 0;
  for (const [key, weight] of SCORE_WEIGHTS) score += p[key] * weight;
  const boost = d.isVerified ? SCORE_VERIFIED_BOOST : 1.0;
  return Math.round(score * boost * 100) / 100;
}

// A score as X Score's badge writes it.
function scoreLabel(score) {
  return score.toFixed(2);
}

// Promoted posts hidden since the app last asked (HIDDEN).
let hiddenAds = 0;
function takeHidden() {
  const n = hiddenAds;
  hiddenAds = 0;
  return n;
}

// Posts pressed and what came of it, by site and status: 'clipped'.
const remembered = new Map();
function remember(key) {
  remembered.delete(key);
  remembered.set(key, true);
  while (remembered.size > MAX_REMEMBERED) remembered.delete(remembered.keys().next().value);
}

// The pressed buttons waiting for the app's answer, by press number.
const waiting = new Map();
let presses = 0;

const CLIP_PATHS = [
  'M12 7v6',
  'M15 10H9',
  'M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z',
];
const CHECK_PATHS = ['M20 6 9 17l-5-5'];

// Lucide's line icons (ISC), the same the app draws.
function icon(paths) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  for (const [name, value] of [
    ['viewBox', '0 0 24 24'], ['fill', 'none'], ['stroke', 'currentColor'], ['stroke-width', '2'],
    ['stroke-linecap', 'round'], ['stroke-linejoin', 'round'], ['aria-hidden', 'true'],
  ]) svg.setAttribute(name, value);
  for (const d of paths) {
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', d);
    svg.appendChild(path);
  }
  return svg;
}

// One box of the same size in every state, so the site's row never moves:
// the clip icon, or a check mark once clipped. The words are the button's
// accessible name and its tooltip, and the app's status bar says them.
const STYLE =
  'button{all:initial;box-sizing:border-box;display:inline-flex;align-items:center;justify-content:center;' +
  'width:34px;height:34px;padding:0;border-radius:9999px;cursor:pointer;' +
  'color:var(--row,rgb(113,118,123));background:transparent;' +
  'transition:color .15s,background-color .15s}' +
  `button:hover{color:rgb(${ACCENT});background:rgba(${ACCENT},.1)}` +
  `button:focus-visible{outline:2px solid rgb(${ACCENT});outline-offset:1px}` +
  'svg{width:18px;height:18px;flex:none}' +
  '.done{display:none}' +
  `button[data-state="clipped"]{color:rgb(${ACCENT})}` +
  'button[data-state="clipped"] .clip{display:none}' +
  'button[data-state="clipped"] .done{display:inline}' +
  'button[data-state="pending"]{opacity:.5;cursor:progress}' +
  // The score: quiet, the row's colour, one width for every value (up to
  // 246.01, the largest the formula gives), so the row never moves.
  '.score{all:initial;box-sizing:border-box;display:inline-flex;align-items:center;justify-content:flex-end;' +
  'width:46px;height:34px;padding:0 2px 0 0;cursor:default;user-select:none;white-space:nowrap;' +
  'font:12px/1 system-ui,-apple-system,"Segoe UI",sans-serif;font-variant-numeric:tabular-nums;' +
  'color:var(--row,rgb(113,118,123))}' +
  '.score[hidden]{display:none}';

// What the score's tooltip says.
const SCORE_TITLE = 'Engagement score, from the counts shown on this post (X Score formula)';

// Sets styles on our own element so the page's style sheets can not
// change them.
function pin(el, styles) {
  for (const name in styles) el.style.setProperty(name, styles[name], 'important');
}

// The element of one post: {host, button, score, site, status, state}. The
// button is in it with OPTIONS.clip, the score with OPTIONS.score.
function makeButton(site, colour) {
  const host = document.createElement(TAG);
  // The newer X client does not open a post for a click on an element
  // marked so (from the owner's X Score extension).
  host.setAttribute('data-navigation-stop', '');
  pin(host, {
    display: 'inline-flex', 'align-items': 'center', flex: 'none', margin: '0 0 0 4px', padding: '0',
    border: '0', background: 'none', position: 'static', opacity: '1', visibility: 'visible',
  });
  if (colour) host.style.setProperty('--row', colour);
  let root;
  try {
    root = host.attachShadow({ mode: 'closed' });
  } catch (e) {
    return null;
  }
  const style = document.createElement('style');
  style.textContent = STYLE;
  const button = document.createElement('button');
  button.type = 'button';
  const clip = icon(CLIP_PATHS);
  clip.setAttribute('class', 'clip');
  const done = icon(CHECK_PATHS);
  done.setAttribute('class', 'done');
  button.append(clip, done);
  const score = document.createElement('span');
  score.className = 'score';
  score.title = SCORE_TITLE;
  score.hidden = true;
  root.append(style);
  if (OPTIONS.score) root.append(score);
  if (OPTIONS.clip) root.append(button);
  const item = { host: host, button: button, score: score, shown: '', site: site, status: '', state: 'idle', last: 0, timer: 0 };
  show(item, 'idle');
  // The page sees none of the clicks on the button or the score, so it
  // does not open the post or start anything of its own.
  const stop = (event) => event.stopPropagation();
  for (const type of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'dblclick', 'auxclick']) {
    button.addEventListener(type, stop);
    score.addEventListener(type, stop);
  }
  score.addEventListener('click', (event) => {
    event.preventDefault();
    event.stopPropagation();
  });
  button.addEventListener('click', (event) => {
    event.preventDefault();
    event.stopPropagation();
    // Only a real press by the user; never one the page made up.
    if (!event.isTrusted) return;
    press(item);
  });
  return item;
}

// Shows `score` (a number, or null for none) beside the button; writes
// only when it changes.
function showScore(item, score) {
  const text = score === null ? '' : scoreLabel(score);
  if (text === item.shown) return;
  item.shown = text;
  item.score.textContent = text;
  item.score.hidden = text === '';
}

function show(item, state, why) {
  item.state = state;
  item.button.setAttribute('data-state', state);
  const title =
    state === 'clipped' ? 'Clipped. Press again to see where it is.' :
    state === 'pending' ? 'Clipping…' :
    why ? `Not clipped: ${why}` : 'Clip this post';
  item.button.title = title;
  item.button.setAttribute('aria-label', state === 'clipped' ? 'Clipped' : 'Clip this post');
}

// Whether the user could have seen the button they pressed: shown, not
// see-through (itself or anything around it), of a size one can see, and
// on screen.
//
// A known limit, accepted (memory/decisions.md, 2026-12-04, "post-clip"):
// this can not see something the page draws OVER the button that lets the
// click through (`pointer-events: none`). Such a decoy can make a press
// meant for it land on the button. The press is still the user's own, at
// that spot; the page only lied about what was there. The script runs on
// x.com alone, so the liar would be X, and all it gets is one note in
// clips/ of a post on that page: escaped, rate-limited, said in the app's
// status bar, undone by deleting the file. The browser's own test
// (IntersectionObserver `trackVisibility`) counts X's empty fixed layers as
// covering and refused every press on the real site; a test of our own
// would refuse honest presses where nobody here can check. Reconsider for
// a site whose pages others can style, or a press that does more than
// save a note.
function seen(item) {
  const host = item.host;
  if (!host.isConnected) return false;
  if (typeof host.checkVisibility === 'function' &&
      !host.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true })) {
    return false;
  }
  const r = item.button.getBoundingClientRect();
  return r.width >= MIN_SIDE && r.height >= MIN_SIDE && r.bottom > 0 && r.right > 0 &&
    r.top < window.innerHeight && r.left < window.innerWidth;
}

function press(item) {
  const now = Date.now();
  if (item.state === 'pending' || now - item.last < PRESS_GAP_MS) return;
  item.last = now;
  if (!seen(item)) return;
  const post = item.post;
  if (!post || !post.isConnected) return;
  let data;
  try {
    data = item.site.read(post);
  } catch (e) {
    data = null;
  }
  if (!data || !data.url) {
    show(item, 'idle', 'this post could not be read');
    return;
  }
  const send = globalThis[BINDING];
  if (typeof send !== 'function') {
    show(item, 'idle', 'the app is not listening on this page; reload it');
    return;
  }
  presses += 1;
  const n = presses;
  data.v = 1;
  data.site = item.site.id;
  data.n = n;
  show(item, 'pending');
  waiting.set(n, item);
  item.timer = setTimeout(() => {
    if (waiting.get(n) === item) {
      waiting.delete(n);
      show(item, 'idle', 'the app did not answer');
    }
  }, ANSWER_MS);
  try {
    send(JSON.stringify(data));
  } catch (e) {
    waiting.delete(n);
    clearTimeout(item.timer);
    show(item, 'idle', 'it could not be sent');
  }
}

// The app's answer to press `n`: 'saved' or 'already' marks the post
// clipped; 'off' and 'failed' leave it as it was.
function answer(n, outcome) {
  const item = waiting.get(n);
  if (!item) return;
  waiting.delete(n);
  clearTimeout(item.timer);
  if (outcome === 'saved' || outcome === 'already') {
    remember(`${item.site.id}:${item.status}`);
    show(item, 'clipped');
  } else if (outcome === 'off') {
    show(item, 'idle', 'Clip buttons on posts are off in the settings');
  } else if (outcome === 'failed') {
    show(item, 'idle', 'see the status bar of the app');
  } else {
    show(item, 'idle', 'the app gave no answer it knows');
  }
}
