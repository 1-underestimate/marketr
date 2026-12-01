/* demo.js: the interactive app window ("Try it").
   Mirrors the real app's structure: section chips, an icon rail, a file tree,
   panes with tab strips. All data is sample data and lives in memory only.
   Depends on window.Marktr (main.js). Plain script, no modules. */
(function () {
  'use strict';

  var M = window.Marktr;
  var app = document.getElementById('app');
  if (!M || !app) return;

  var t = M.t;
  var Spring = M.Spring;
  var SP = M.SPRINGS;
  var doc = document;

  var DATE = '2026-12-01';
  var NET = { ig: 'Instagram', x: 'X', tt: 'TikTok' };
  var SECTIONS = ['social', 'story', 'research'];
  var SECTION_NAME = { social: 'Social', story: 'Story', research: 'Research' };
  var BASE = ['Hooks', 'Formats', 'Timing', 'Script draft', 'Launch plan'];
  /* graph: base note positions (0..1 of the view) and, per topic, where its clips fan out [start angle, step] */
  var GPOS = { 'Hooks': [0.3, 0.36], 'Formats': [0.66, 0.28], 'Timing': [0.6, 0.72], 'Script draft': [0.16, 0.7], 'Launch plan': [0.87, 0.62] };
  var GANG = { 'Hooks': [-1.95, -0.62], 'Formats': [-1.45, 0.62], 'Timing': [1.25, 0.62], 'Script draft': [2.6, 0.6], 'Launch plan': [0.4, 0.6] };
  var AUTO_ORDER = ['p4', 'p1', 'p7', 'p5', 'p8', 'p2', 'p6', 'p3', 'p9'];
  var ASSETS = ['launch-cut.mp4', 'cover.png', 'voice-take-2.m4a'];

  /* ---------- state (memory only) ---------- */
  var S;
  function freshState() {
    return {
      section: 'social',
      clips: [],
      clippedPost: {},
      seq: 0,
      notes: {
        social: { open: false, tabs: [], active: null },
        story: { open: true, tabs: ['n:Script draft'], active: 'n:Script draft' },
        research: { open: false, tabs: [], active: null }
      },
      mode: 'preview',
      graph: false,
      tree: { clips: false, notes: true, assets: false, posts: false },
      treeHidden: false,
      selected: null,
      mview: 'feeds',
      url: null,
      fresh: null
    };
  }
  S = freshState();

  /* ---------- tiny DOM helpers ---------- */
  function h(tag, cls, text) {
    var e = doc.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function btn(cls, text, label) {
    var b = h('button', cls, text);
    b.type = 'button';
    if (label) b.setAttribute('aria-label', label);
    return b;
  }
  function svg(name) {
    var s = h('span', 'ico');
    s.setAttribute('aria-hidden', 'true');
    s.innerHTML = ICONS[name] || '';
    return s;
  }
  function qs(sel, ctx) { return (ctx || app).querySelector(sel); }
  function qsa(sel, ctx) { return Array.prototype.slice.call((ctx || app).querySelectorAll(sel)); }
  function sleep(ms) { return new Promise(function (r) { window.setTimeout(r, ms); }); }
  function reduced() { return M.isReduced(); }
  function narrow() { return app.clientWidth > 0 && app.clientWidth < 720; }
  function posts() { return t('data.posts') || []; }
  function postById(id) { var p = posts(); for (var i = 0; i < p.length; i++) if (p[i].id === id) return p[i]; return null; }
  function clipById(id) { for (var i = 0; i < S.clips.length; i++) if (S.clips[i].id === id) return S.clips[i]; return null; }
  function emitLayout() { try { app.dispatchEvent(new CustomEvent('demo:layout')); } catch (e) { /* old browser */ } }

  var I = 'viewBox="0 0 16 16"';
  var ICONS = {
    files: '<svg ' + I + '><path d="M2.5 4.5h4l1.5 1.5h5.5v6.5h-11z"/></svg>',
    notes: '<svg ' + I + '><path d="M4 2.5h5.5l2.5 2.5v8.5H4z"/><path d="M6 7.5h4M6 10h4"/></svg>',
    browser: '<svg ' + I + '><circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c2.2 2.4 2.2 8.6 0 11M8 2.5c-2.2 2.4-2.2 8.6 0 11"/></svg>',
    columns: '<svg ' + I + '><rect x="2" y="3" width="3.3" height="10" rx="1"/><rect x="6.35" y="3" width="3.3" height="10" rx="1"/><rect x="10.7" y="3" width="3.3" height="10" rx="1"/></svg>',
    story: '<svg ' + I + '><rect x="2" y="3.5" width="12" height="9" rx="1.5"/><path d="M6 3.5v9M10 3.5v9"/></svg>',
    graph: '<svg ' + I + '><circle cx="4" cy="11" r="1.8"/><circle cx="11.5" cy="4.5" r="1.8"/><circle cx="12" cy="11.5" r="1.4"/><path d="M5.4 9.8l4.7-4M5.8 11.2h4.8"/></svg>',
    folder: '<svg ' + I + '><path d="M2 4.5h4l1.5 1.5H14v6.5H2z"/></svg>',
    file: '<svg ' + I + '><path d="M4 2.5h5.5L12 5v8.5H4z"/></svg>',
    media: '<svg ' + I + '><rect x="2.5" y="3.5" width="11" height="9" rx="1.5"/><path d="M7 6.3v3.4L9.8 8z"/></svg>',
    chev: '<svg ' + I + '><path d="M6 4l4 4-4 4"/></svg>',
    clip: '<svg ' + I + '><path d="M4.5 2.5h7v11L8 11l-3.5 2.5z"/></svg>',
    check: '<svg ' + I + '><path d="M3.5 8.5l3 3 6-7"/></svg>',
    close: '<svg ' + I + '><path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/></svg>',
    back: '<svg ' + I + '><path d="M9.5 4L5.5 8l4 4"/></svg>',
    fwd: '<svg ' + I + '><path d="M6.5 4l4 4-4 4"/></svg>',
    reload: '<svg ' + I + '><path d="M12.5 8a4.5 4.5 0 1 1-1.3-3.2M12.5 3v2.5H10"/></svg>',
    lock: '<svg ' + I + '><rect x="4" y="7" width="8" height="6" rx="1.2"/><path d="M5.8 7V5.5a2.2 2.2 0 0 1 4.4 0V7"/></svg>',
    plus: '<svg ' + I + '><path d="M8 3.5v9M3.5 8h9"/></svg>',
    eye: '<svg ' + I + '><path d="M1.8 8s2.3-4 6.2-4 6.2 4 6.2 4-2.3 4-6.2 4-6.2-4-6.2-4z"/><circle cx="8" cy="8" r="1.8"/></svg>',
    code: '<svg ' + I + '><path d="M6 4.5L2.5 8 6 11.5M10 4.5L13.5 8 10 11.5"/></svg>',
    play: '<svg ' + I + '><path d="M5.5 3.8v8.4L12 8z"/></svg>'
  };

  /* ---------- frame ---------- */
  var el = {};
  function buildFrame() {
    app.innerHTML = '';
    app.setAttribute('role', 'group');
    app.setAttribute('aria-roledescription', 'demo');

    var top = h('div', 'app-top');
    var mark = h('span', 'app-mark');
    mark.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect width="24" height="24" rx="6" class="mark-bg"/><path d="M13.5 5h5v9l-2.5-1.8-2.5 1.8z" class="mark-notch"/></svg>';
    el.title = h('span', 'app-name', M.brand.name);
    el.hint = h('span', 'app-hint');
    el.hint.setAttribute('aria-live', 'polite');
    var glyphs = h('span', 'app-glyphs');
    glyphs.setAttribute('aria-hidden', 'true');
    glyphs.innerHTML = '<i></i><i></i><i></i>';
    top.appendChild(mark); top.appendChild(el.title); top.appendChild(el.hint); top.appendChild(glyphs);

    el.bar = h('div', 'app-sections');
    el.bar.setAttribute('role', 'tablist');

    el.main = h('div', 'app-main');
    el.rail = h('div', 'app-rail');
    el.tree = h('div', 'app-tree');
    el.panes = h('div', 'app-panes');
    el.main.appendChild(el.rail); el.main.appendChild(el.tree); el.main.appendChild(el.panes);

    el.sw = h('div', 'app-switch');
    el.sw.setAttribute('role', 'tablist');

    el.status = h('div', 'app-status');
    el.fx = h('div', 'app-fx');
    el.fx.setAttribute('aria-hidden', 'true');
    el.live = h('div', 'sr-only');
    el.live.setAttribute('aria-live', 'polite');

    [top, el.bar, el.main, el.sw, el.status, el.fx, el.live].forEach(function (n) { app.appendChild(n); });
    buildRail();
  }

  function buildRail() {
    el.rail.innerHTML = '';
    var items = [
      ['files', 'Files', function () { S.treeHidden = !S.treeHidden; app.classList.toggle('no-tree', S.treeHidden); renderRail(); emitLayout(); }],
      ['columns', 'SNS Columns', function () { switchSection('social'); }],
      ['story', 'Storyboard', function () { switchSection('story'); }],
      ['browser', 'Browser', function () { switchSection('research'); }],
      ['notes', 'Notes', function () { openNotesPane(); }],
      ['graph', 'Graph', function () { openNotesPane(); setGraph(!S.graph); }]
    ];
    items.forEach(function (it) {
      var b = btn('rail-btn', null, it[1]);
      b.setAttribute('data-rail', it[0]);
      b.title = it[1];
      b.appendChild(svg(it[0]));
      b.addEventListener('click', it[2]);
      el.rail.appendChild(b);
    });
    renderRail();
  }
  function renderRail() {
    qsa('.rail-btn', el.rail).forEach(function (b) {
      var k = b.getAttribute('data-rail');
      var on = (k === 'files' && !S.treeHidden) ||
        (k === 'columns' && S.section === 'social') ||
        (k === 'story' && S.section === 'story') ||
        (k === 'browser' && S.section === 'research') ||
        (k === 'graph' && S.graph && notesState().open);
      b.classList.toggle('on', !!on);
      b.setAttribute('aria-pressed', String(!!on));
    });
  }

  /* ---------- section chips ---------- */
  function renderSections() {
    el.bar.innerHTML = '';
    SECTIONS.forEach(function (s, i) {
      var b = btn('sec-chip');
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', String(S.section === s));
      b.setAttribute('data-section', s);
      b.appendChild(h('span', 'sec-num', String(i + 1)));
      b.appendChild(h('span', 'sec-name', SECTION_NAME[s]));
      b.addEventListener('click', function () { switchSection(s); });
      el.bar.appendChild(b);
    });
    var plus = btn('sec-plus', null, '+');
    plus.appendChild(svg('plus'));
    plus.tabIndex = -1;
    plus.setAttribute('aria-hidden', 'true');
    el.bar.appendChild(plus);
  }

  /* ---------- file tree ---------- */
  function renderTree() {
    el.tree.innerHTML = '';
    var head = h('div', 'tree-head');
    head.appendChild(h('span', 'tree-ws', (M.brand.workspace || 'Sample-project')));
    el.tree.appendChild(head);
    var list = h('div', 'tree-list');
    list.setAttribute('role', 'tree');
    el.tree.appendChild(list);

    function folder(key, name, count) {
      var row = btn('tree-row tree-folder');
      row.setAttribute('role', 'treeitem');
      row.setAttribute('aria-expanded', String(!!S.tree[key]));
      row.setAttribute('data-folder', key);
      var chev = svg('chev');
      chev.className += ' tree-chev';
      row.appendChild(chev);
      row.appendChild(svg('folder'));
      row.appendChild(h('span', 'tree-name', name));
      if (count != null) {
        var badge = h('span', 'tree-badge', String(count));
        if (!count) badge.classList.add('zero');
        row.appendChild(badge);
      }
      row.addEventListener('click', function () { S.tree[key] = !S.tree[key]; renderTree(); emitLayout(); });
      list.appendChild(row);
      return row;
    }
    function file(path, name, icon, onOpen, depth) {
      var row = btn('tree-row tree-file' + (depth ? ' d' + depth : ''));
      row.setAttribute('role', 'treeitem');
      row.setAttribute('data-path', path);
      if (S.selected === path) row.classList.add('sel');
      row.appendChild(svg(icon || 'file'));
      row.appendChild(h('span', 'tree-name', name));
      row.addEventListener('click', function () { S.selected = path; onOpen(); });
      list.appendChild(row);
      return row;
    }

    folder('clips', 'clips', S.clips.length);
    if (S.tree.clips) {
      S.clips.forEach(function (c) {
        var r = file('clips/' + c.file, c.file, 'file', function () { openNote('c:' + c.id); }, 1);
        r.setAttribute('data-clip', c.id);
        if (S.fresh === c.id) r.classList.add('row-new');
      });
    }
    folder('notes', 'notes');
    if (S.tree.notes) {
      BASE.forEach(function (n) {
        file('notes/' + n + '.md', n + '.md', 'file', function () { openNote('n:' + n); }, 1);
      });
    }
    folder('assets', 'assets');
    if (S.tree.assets) {
      ASSETS.forEach(function (a) {
        file('assets/' + a, a, 'media', function () { renderTree(); toast(t('demo.mediaHint'), null); }, 1);
      });
    }
    folder('posts', 'posts');
    if (S.selected && !S.tree.clips && S.selected.indexOf('clips/') === 0) { /* hidden selection is fine */ }
  }

  /* ---------- panes ---------- */
  function notesState() { return S.notes[S.section]; }
  function paneKinds() {
    var k = [];
    if (S.section === 'social') k.push('feeds');
    if (S.section === 'story') k.push('story');
    if (S.section === 'research') k.push('browser');
    if (notesState().open) k.push('notes');
    return k;
  }
  var paneEls = {}; /* section:kind -> element, reused so scroll positions survive */
  function paneFor(kind) {
    var key = S.section + ':' + kind;
    if (!paneEls[key]) {
      var p = h('section', 'pane pane-' + kind);
      p.setAttribute('data-kind', kind);
      p.appendChild(h('div', 'pane-tabs'));
      p.appendChild(h('div', 'pane-body'));
      paneEls[key] = p;
    }
    return paneEls[key];
  }
  function paneTitle(kind) {
    return { feeds: 'SNS Columns', notes: 'Notes', story: 'Storyboard', browser: 'Browser' }[kind] || kind;
  }

  function fillPane(p) {
    var kind = p.getAttribute('data-kind');
    if (kind === 'feeds') fillFeeds(p);
    else if (kind === 'notes') fillNotes(p);
    else if (kind === 'story') fillStory(p);
    else if (kind === 'browser') fillBrowser(p);
  }

  function renderPanes() {
    var kinds = paneKinds();
    el.panes.innerHTML = '';
    el.panes.setAttribute('data-count', String(kinds.length));
    kinds.forEach(function (k) {
      var p = paneFor(k);
      fillPane(p);
      el.panes.appendChild(p);
    });
    if (kinds.indexOf(S.mview) < 0 && S.mview !== 'files') S.mview = kinds[0];
    el.main.setAttribute('data-mview', S.mview);
    renderSwitch();
    renderStatus();
    renderRail();
  }

  function renderSwitch() {
    el.sw.innerHTML = '';
    var views = ['files'].concat(paneKinds());
    views.forEach(function (v) {
      var b = btn('sw-btn');
      b.setAttribute('role', 'tab');
      b.setAttribute('data-view', v);
      b.setAttribute('aria-selected', String(S.mview === v));
      b.appendChild(h('span', null, v === 'files' ? t('demo.files') : paneTitle(v)));
      if (v === 'files') {
        var badge = h('span', 'sw-badge', String(S.clips.length));
        if (!S.clips.length) badge.classList.add('zero');
        b.appendChild(badge);
      }
      b.addEventListener('click', function () { setMView(v); });
      el.sw.appendChild(b);
    });
  }
  function setMView(v) {
    S.mview = v;
    el.main.setAttribute('data-mview', v);
    qsa('.sw-btn', el.sw).forEach(function (b) { b.setAttribute('aria-selected', String(b.getAttribute('data-view') === v)); });
    var g = qs('.graph-view');
    if (g) drawGraph(g);
    emitLayout();
  }

  function renderStatus() {
    el.status.innerHTML = '';
    var left = h('span', 'st-left');
    left.appendChild(h('i', 'st-dot'));
    left.appendChild(h('span', null, SECTION_NAME[S.section] + ' · ' + t('demo.panes', { n: paneKinds().length })));
    var right = h('span', 'st-right');
    right.appendChild(h('span', 'mono', 'clips/ ' + S.clips.length));
    right.appendChild(h('span', 'st-sample', t('demo.sample')));
    el.status.appendChild(left);
    el.status.appendChild(right);
  }

  /* --- feeds pane --- */
  function fillFeeds(p) {
    var tabs = p.querySelector('.pane-tabs');
    var body = p.querySelector('.pane-body');
    tabs.innerHTML = '';
    body.innerHTML = '';
    var feeds = h('div', 'feeds');
    body.appendChild(feeds);
    ['ig', 'x', 'tt'].forEach(function (net, i) {
      var tab = btn('ptab' + (i === 0 ? ' on' : ''), null);
      tab.appendChild(h('span', 'net-dot net-' + net));
      tab.appendChild(h('span', null, NET[net]));
      tabs.appendChild(tab);

      var col = h('div', 'feed');
      col.setAttribute('data-net', net);
      var head = h('div', 'feed-head');
      head.appendChild(h('span', 'feed-name', NET[net]));
      head.appendChild(h('span', 'feed-meta mono', 'sample'));
      col.appendChild(head);
      var list = h('div', 'feed-list');
      posts().filter(function (x) { return x.net === net; }).forEach(function (post) { list.appendChild(postEl(post)); });
      col.appendChild(list);
      feeds.appendChild(col);

      tab.addEventListener('click', function () {
        qsa('.ptab', tabs).forEach(function (x) { x.classList.toggle('on', x === tab); });
        feeds.scrollTo({ left: Math.max(0, col.offsetLeft - 8), behavior: reduced() ? 'auto' : 'smooth' });
        col.classList.remove('flash'); void col.offsetWidth; col.classList.add('flash');
      });
    });
    tabs.appendChild(h('span', 'ptab-fill'));
  }

  function postEl(post) {
    var card = h('article', 'post');
    card.setAttribute('data-post', post.id);
    var head = h('div', 'post-head');
    var av = h('span', 'avatar av' + (post.handle.length % 4), post.name.charAt(0));
    av.setAttribute('aria-hidden', 'true');
    var who = h('span', 'post-who');
    who.appendChild(h('span', 'post-name', post.name));
    who.appendChild(h('span', 'post-handle mono', post.handle));
    head.appendChild(av); head.appendChild(who);
    card.appendChild(head);
    card.appendChild(h('p', 'post-text', post.text));
    if (post.media) {
      var media = h('div', 'post-media media-' + post.net);
      media.setAttribute('aria-hidden', 'true');
      media.appendChild(svg('play'));
      media.appendChild(h('span', 'mono', post.net === 'ig' ? '1/5' : '0:18'));
      card.appendChild(media);
    }
    var foot = h('div', 'post-foot');
    var done = !!S.clippedPost[post.id];
    var b = btn('clip-btn' + (done ? ' done' : ''), null);
    b.appendChild(svg(done ? 'check' : 'clip'));
    b.appendChild(h('span', null, done ? t('demo.clipped') : t('demo.clip')));
    b.disabled = done;
    b.setAttribute('data-clip-post', post.id);
    b.addEventListener('click', function () { clipPost(post.id); });
    foot.appendChild(h('span', 'post-time mono', ['2m', '14m', '1h', '3h'][post.id.charCodeAt(1) % 4]));
    foot.appendChild(b);
    card.appendChild(foot);
    return card;
  }

  /* --- story pane --- */
  function fillStory(p) {
    var tabs = p.querySelector('.pane-tabs');
    var body = p.querySelector('.pane-body');
    tabs.innerHTML = '';
    body.innerHTML = '';
    var tab = btn('ptab on', null);
    tab.appendChild(svg('story'));
    tab.appendChild(h('span', null, t('demo.storyTitle')));
    tabs.appendChild(tab);
    tabs.appendChild(h('span', 'ptab-fill'));
    var wrap = h('div', 'story');
    var hd = h('div', 'story-head');
    hd.appendChild(h('h4', 'story-title', t('demo.storyTitle')));
    hd.appendChild(h('span', 'chip-next mono', t('demo.storyNext')));
    wrap.appendChild(hd);
    wrap.appendChild(h('p', 'story-sub', t('demo.storySub')));
    var grid = h('div', 'story-grid');
    (t('data.story') || []).forEach(function (name, i) {
      var panel = h('div', 'story-panel');
      panel.style.setProperty('--i', i);
      panel.appendChild(h('span', 'sp-frame'));
      panel.appendChild(h('span', 'sp-name', name));
      panel.appendChild(h('i', 'sp-line'));
      panel.appendChild(h('i', 'sp-line short'));
      grid.appendChild(panel);
    });
    wrap.appendChild(grid);
    body.appendChild(wrap);
  }

  /* --- browser pane --- */
  function fillBrowser(p) {
    var tabs = p.querySelector('.pane-tabs');
    var body = p.querySelector('.pane-body');
    var page = t('data.page');
    var url = S.url || page.url;
    tabs.innerHTML = '';
    body.innerHTML = '';
    var tab = btn('ptab on', null);
    tab.appendChild(svg('browser'));
    tab.appendChild(h('span', null, S.url && S.url !== page.url ? hostOf(S.url) : page.title));
    tabs.appendChild(tab);
    var plus = btn('ptab-plus', null, 'New tab');
    plus.appendChild(svg('plus'));
    plus.addEventListener('click', function () { flashPage(p); });
    tabs.appendChild(plus);
    tabs.appendChild(h('span', 'ptab-fill'));

    var bar = h('div', 'bz-bar');
    var back = btn('bz-btn', null, 'Back'); back.appendChild(svg('back'));
    var fwd = btn('bz-btn', null, 'Forward'); fwd.appendChild(svg('fwd'));
    var rel = btn('bz-btn', null, 'Reload'); rel.appendChild(svg('reload'));
    rel.addEventListener('click', function () { flashPage(p); });
    back.addEventListener('click', function () { if (S.url) { S.url = null; fillBrowser(p); } });
    var field = h('label', 'bz-field');
    field.appendChild(svg('lock'));
    var input = h('input', 'bz-input mono');
    input.type = 'text';
    input.value = url;
    input.spellcheck = false;
    input.setAttribute('aria-label', 'Address');
    input.addEventListener('keydown', function (e) {
      if (e.key === 'Enter') {
        var v = input.value.trim();
        if (v) { S.url = /^https?:\/\//.test(v) ? v : 'https://' + v.replace(/\s+/g, '-'); fillBrowser(p); flashPage(p); }
      }
    });
    field.appendChild(input);
    var clip = btn('bz-clip', null);
    clip.appendChild(svg('clip'));
    clip.appendChild(h('span', null, t('demo.clip')));
    clip.title = t('demo.browserClipHint');
    clip.setAttribute('data-clip-page', '1');
    clip.addEventListener('click', function () { clipPage(p); });
    [back, fwd, rel, field, clip].forEach(function (n) { bar.appendChild(n); });
    body.appendChild(bar);

    var view = h('div', 'bz-page');
    var art = h('article', 'bz-doc');
    art.appendChild(h('span', 'bz-site mono', hostOf(url)));
    art.appendChild(h('h4', 'bz-h', page.h));
    art.appendChild(h('p', 'bz-p', page.p1));
    var q = h('blockquote', 'bz-quote', page.quote);
    art.appendChild(q);
    art.appendChild(h('p', 'bz-p', page.p2));
    var bars = h('div', 'bz-bars');
    for (var i = 0; i < 4; i++) bars.appendChild(h('i', i === 3 ? 'short' : null));
    art.appendChild(bars);
    view.appendChild(art);
    body.appendChild(view);
  }
  function hostOf(u) { var m = /^https?:\/\/([^\/?#]+)/.exec(u || ''); return m ? m[1] : (u || ''); }
  function flashPage(p) {
    var v = p.querySelector('.bz-page');
    if (!v || reduced()) return;
    v.classList.remove('reload'); void v.offsetWidth; v.classList.add('reload');
  }

  /* --- notes pane --- */
  function fillNotes(p) {
    var ns = notesState();
    var tabs = p.querySelector('.pane-tabs');
    var body = p.querySelector('.pane-body');
    tabs.innerHTML = '';
    body.innerHTML = '';
    ns.tabs.forEach(function (key) {
      var tab = btn('ptab' + (key === ns.active ? ' on' : ''), null);
      tab.appendChild(svg('notes'));
      tab.appendChild(h('span', 'ptab-label', noteTitle(key)));
      tab.addEventListener('click', function () { ns.active = key; S.graph = false; fillNotes(p); renderRail(); });
      var x = h('span', 'ptab-x');
      x.setAttribute('role', 'button');
      x.setAttribute('aria-label', 'Close ' + noteTitle(key));
      x.tabIndex = 0;
      x.appendChild(svg('close'));
      function close(e) { e.stopPropagation(); closeNoteTab(key); }
      x.addEventListener('click', close);
      x.addEventListener('keydown', function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); close(e); } });
      tab.appendChild(x);
      tabs.appendChild(tab);
    });
    tabs.appendChild(h('span', 'ptab-fill'));
    var tools = h('span', 'ptab-tools');
    var modeBtn = btn('tool-btn' + (S.mode === 'source' ? ' on' : ''), null);
    modeBtn.setAttribute('data-tool', 'mode');
    modeBtn.setAttribute('aria-pressed', String(S.mode === 'source'));
    modeBtn.appendChild(svg(S.mode === 'source' ? 'code' : 'eye'));
    modeBtn.appendChild(h('span', null, S.mode === 'source' ? t('demo.source') : t('demo.preview')));
    modeBtn.addEventListener('click', function () { S.mode = S.mode === 'source' ? 'preview' : 'source'; S.graph = false; fillNotes(p); renderRail(); });
    var graphBtn = btn('tool-btn' + (S.graph ? ' on' : ''), null);
    graphBtn.setAttribute('data-tool', 'graph');
    graphBtn.setAttribute('aria-pressed', String(S.graph));
    graphBtn.appendChild(svg('graph'));
    graphBtn.appendChild(h('span', null, t('demo.graph')));
    graphBtn.addEventListener('click', function () { setGraph(!S.graph); });
    tools.appendChild(modeBtn);
    tools.appendChild(graphBtn);
    tabs.appendChild(tools);

    if (S.graph) {
      var g = h('div', 'graph-view');
      body.appendChild(g);
      drawGraph(g);
    } else {
      body.appendChild(noteView(ns.active));
    }
  }
  function notesPaneEl() { return el.panes.querySelector('.pane-notes'); }
  function setGraph(on) {
    S.graph = on;
    var p = notesPaneEl();
    if (p) {
      fillNotes(p);
      var v = p.querySelector('.graph-view, .note-view');
      if (v && !reduced()) { v.classList.remove('enter'); void v.offsetWidth; v.classList.add('enter'); }
    }
    renderRail();
  }

  function noteTitle(key) {
    if (!key) return '';
    if (key.indexOf('n:') === 0) return key.slice(2);
    var c = clipById(key.slice(2));
    return c ? c.file.replace(/\.md$/, '') : '';
  }
  function notePath(key) {
    if (key.indexOf('n:') === 0) return 'notes/' + key.slice(2) + '.md';
    var c = clipById(key.slice(2));
    return c ? 'clips/' + c.file : '';
  }
  function linksIn(name) {
    var body = (t('data.notes') || {})[name] || '';
    var out = [];
    body.replace(/\[\[([^\]]+)\]\]/g, function (_, n) { out.push(n); return _; });
    return out;
  }
  function backlinks(name) {
    return BASE.filter(function (b) { return b !== name && linksIn(b).indexOf(name) >= 0; });
  }
  function clipsFor(topic) { return S.clips.filter(function (c) { return c.topic === topic; }); }

  function inline(parent, text) {
    var parts = text.split(/\[\[([^\]]+)\]\]/);
    parts.forEach(function (part, i) {
      if (i % 2 === 0) { if (part) parent.appendChild(doc.createTextNode(part)); return; }
      parent.appendChild(wikiLink(part));
    });
  }
  function wikiLink(name) {
    var a = btn('wikilink', name);
    a.addEventListener('click', function () {
      if (BASE.indexOf(name) >= 0) { openNote('n:' + name); return; }
      for (var i = 0; i < S.clips.length; i++) if (S.clips[i].file.replace(/\.md$/, '') === name) { openNote('c:' + S.clips[i].id); return; }
    });
    return a;
  }

  function sourceOf(key) {
    if (key.indexOf('n:') === 0) {
      var name = key.slice(2);
      var lines = ['# ' + name, '', (t('data.notes') || {})[name] || ''];
      var cl = clipsFor(name);
      if (cl.length) { lines.push(''); cl.forEach(function (c) { lines.push('- [[' + c.file.replace(/\.md$/, '') + ']]'); }); }
      return { fm: [], body: lines.join('\n') };
    }
    var c = clipById(key.slice(2));
    if (!c) return { fm: [], body: '' };
    return {
      fm: ['---', 'type: clip', 'url: ' + c.url, 'title: "' + c.title.replace(/"/g, '\\"') + '"', 'clipped: ' + DATE + ' ' + c.time, '---'],
      body: '\n> ' + c.quote + '\n\n[' + c.title + '](' + c.url + ')'
    };
  }

  function noteView(key) {
    var wrap = h('div', 'note-view');
    if (!key) {
      wrap.classList.add('empty');
      wrap.appendChild(h('p', 'note-empty', t('demo.emptyNotes')));
      return wrap;
    }
    var meta = h('div', 'note-meta');
    meta.appendChild(h('span', 'mono', notePath(key)));
    meta.appendChild(h('span', 'note-saved', 'Saved'));
    wrap.appendChild(meta);

    if (S.mode === 'source') {
      var src = sourceOf(key);
      var pre = h('pre', 'note-src mono');
      src.fm.forEach(function (line) {
        var ln = h('span', 'fm-line');
        var m = /^(\w+):(.*)$/.exec(line);
        if (m) { ln.appendChild(h('b', 'fm-key', m[1] + ':')); ln.appendChild(doc.createTextNode(m[2])); }
        else ln.textContent = line;
        pre.appendChild(ln);
        pre.appendChild(doc.createTextNode('\n'));
      });
      pre.appendChild(doc.createTextNode(src.body));
      wrap.appendChild(pre);
      return wrap;
    }

    var art = h('article', 'note-doc');
    if (key.indexOf('n:') === 0) {
      var name = key.slice(2);
      art.appendChild(h('h4', 'note-title', name));
      var text = (t('data.notes') || {})[name] || '';
      var ul = null;
      text.split('\n').forEach(function (line) {
        if (/^- /.test(line)) {
          if (!ul) { ul = h('ul', 'note-ul'); art.appendChild(ul); }
          var li = h('li');
          inline(li, line.slice(2));
          ul.appendChild(li);
        } else {
          ul = null;
          var p = h('p');
          inline(p, line);
          art.appendChild(p);
        }
      });
      var cl = clipsFor(name);
      if (cl.length) {
        var ul2 = h('ul', 'note-ul');
        cl.forEach(function (c) { var li = h('li'); li.appendChild(wikiLink(c.file.replace(/\.md$/, ''))); ul2.appendChild(li); });
        art.appendChild(h('p', 'note-label mono', 'clips'));
        art.appendChild(ul2);
      }
      var bl = backlinks(name);
      if (bl.length) art.appendChild(linkedFrom(bl));
    } else {
      var c = clipById(key.slice(2));
      if (!c) return wrap;
      art.appendChild(h('h4', 'note-title', c.title));
      art.appendChild(h('blockquote', 'note-quote', c.quote));
      var lp = h('p', 'note-link');
      var a = btn('extlink', c.url);
      a.addEventListener('click', function () { S.url = c.url; switchSection('research'); });
      lp.appendChild(a);
      art.appendChild(lp);
      art.appendChild(linkedFrom([c.topic]));
    }
    wrap.appendChild(art);
    return wrap;
  }
  function linkedFrom(names) {
    var row = h('div', 'linked-from');
    row.appendChild(h('span', 'mono lf-label', t('demo.linkedFrom')));
    names.forEach(function (n) { row.appendChild(wikiLink(n)); });
    return row;
  }

  /* --- graph --- */
  function drawGraph(g) {
    var W = g.clientWidth || 480;
    var H = g.clientHeight || 300;
    g.innerHTML = '';
    var pos = {};
    BASE.forEach(function (n) { pos['n:' + n] = [GPOS[n][0] * W, GPOS[n][1] * H]; });
    var r = Math.min(W, H) * 0.2;
    BASE.forEach(function (topic) {
      clipsFor(topic).forEach(function (c, i) {
        var ang = GANG[topic][0] + GANG[topic][1] * i;
        var rr = r * (i % 2 ? 1.3 : 1);
        var x = pos['n:' + topic][0] + Math.cos(ang) * rr;
        var y = pos['n:' + topic][1] + Math.sin(ang) * rr;
        pos['c:' + c.id] = [M.clamp(x, 14, W - 14), M.clamp(y, 14, H - 14)];
      });
    });
    var edges = [];
    var seen = {};
    BASE.forEach(function (a) {
      linksIn(a).forEach(function (b) {
        var k = [a, b].sort().join('|');
        if (!seen[k] && pos['n:' + b]) { seen[k] = 1; edges.push(['n:' + a, 'n:' + b, false]); }
      });
    });
    S.clips.forEach(function (c) { edges.push(['n:' + c.topic, 'c:' + c.id, c.id === S.fresh]); });

    edges.forEach(function (e) {
      var a = pos[e[0]], b = pos[e[1]];
      if (!a || !b) return;
      var dx = b[0] - a[0], dy = b[1] - a[1];
      var len = Math.sqrt(dx * dx + dy * dy);
      var line = h('span', 'g-edge' + (e[1].indexOf('c:') === 0 ? ' clip' : ''));
      line.style.width = len + 'px';
      line.style.transform = 'translate(' + a[0] + 'px,' + a[1] + 'px) rotate(' + Math.atan2(dy, dx) + 'rad)';
      var inner = h('i');
      line.appendChild(inner);
      g.appendChild(line);
      if (e[2]) grow(inner, 0.18);
    });
    Object.keys(pos).forEach(function (key) {
      var isClip = key.indexOf('c:') === 0;
      var b = btn('g-node' + (isClip ? ' clip' : ''), null, noteTitle(key));
      b.style.transform = 'translate(' + pos[key][0] + 'px,' + pos[key][1] + 'px)';
      var dot = h('i', 'g-dot');
      b.appendChild(dot);
      var label = h('span', 'g-label', isClip ? shorten(noteTitle(key).replace(DATE + ' ', ''), 22) : noteTitle(key));
      b.appendChild(label);
      b.title = noteTitle(key);
      if (isClip && key.slice(2) === S.fresh) b.classList.add('fresh');
      b.addEventListener('click', function () { openNote(key); });
      g.appendChild(b);
      if (isClip && key.slice(2) === S.fresh) pop(dot, 0.1);
    });
  }
  function shorten(s, n) { return s.length > n ? s.slice(0, n - 1) + '…' : s; }
  function pop(node, delay) {
    if (reduced()) return;
    node.style.transform = 'scale(0)';
    window.setTimeout(function () {
      var s = new Spring(0, { stiffness: SP.pop.stiffness, damping: SP.pop.damping, precision: 0.002,
        onUpdate: function (x) { node.style.transform = 'scale(' + Math.max(0, x) + ')'; },
        onRest: function () { node.style.transform = ''; } });
      s.set(1);
    }, (delay || 0) * 1000);
  }
  function grow(node, delay) {
    if (reduced()) return;
    node.style.transform = 'scaleX(0)';
    window.setTimeout(function () {
      var s = new Spring(0, { stiffness: 180, damping: 22, precision: 0.002,
        onUpdate: function (x) { node.style.transform = 'scaleX(' + Math.max(0, x) + ')'; },
        onRest: function () { node.style.transform = ''; } });
      s.set(1);
    }, (delay || 0) * 1000);
  }

  /* ---------- pane motion: the neighbour makes room while the new pane fades in ---------- */
  function capture() {
    var m = [];
    qsa('.pane, .feed', el.panes).forEach(function (n) { m.push([n, n.getBoundingClientRect()]); });
    return m;
  }
  function playFlip(before) {
    if (reduced() || narrow()) return;
    var items = [];
    before.forEach(function (pair) {
      var n = pair[0], r = pair[1];
      if (!n.isConnected) return;
      var now = n.getBoundingClientRect();
      if (!now.width) return;
      var dx = r.left - now.left;
      var sx = r.width / now.width;
      if (Math.abs(dx) < 0.5 && Math.abs(sx - 1) < 0.003) return;
      items.push({ n: n, dx: dx, sx: sx, pane: n.classList.contains('pane') });
    });
    if (!items.length) return;
    var s = new Spring(1, {
      stiffness: SP.pane.stiffness, damping: SP.pane.damping, precision: 0.002,
      onUpdate: function (p) {
        items.forEach(function (it) {
          if (it.pane) {
            it.n.style.setProperty('--fx', String(1 + (it.sx - 1) * p));
            it.n.style.setProperty('--tx', (it.dx * p) + 'px');
          } else {
            it.n.style.transform = 'translateX(' + (it.dx * p) + 'px)';
          }
        });
      },
      onRest: function () {
        items.forEach(function (it) {
          it.n.style.removeProperty('--fx');
          it.n.style.removeProperty('--tx');
          if (!it.pane) it.n.style.transform = '';
        });
      }
    });
    s.set(0);
  }
  function paneIn(p, i) {
    if (reduced()) return;
    p.style.opacity = '0';
    p.style.transform = 'translateX(22px)';
    window.setTimeout(function () {
      var s = new Spring(0, {
        stiffness: SP.pane.stiffness, damping: SP.pane.damping, precision: 0.002,
        onUpdate: function (x) {
          p.style.opacity = String(M.clamp(x * 1.4, 0, 1));
          p.style.transform = 'translateX(' + ((1 - x) * 22) + 'px)';
        },
        onRest: function () { p.style.opacity = ''; p.style.transform = ''; }
      });
      s.set(1);
    }, (i || 0) * 70);
  }

  /* ---------- actions ---------- */
  function switchSection(s) {
    if (SECTIONS.indexOf(s) < 0) return;
    if (s === S.section) {
      var p0 = paneFor(s === 'research' ? 'browser' : s === 'story' ? 'story' : 'feeds');
      if (s === 'research') fillBrowser(p0);
      return;
    }
    S.section = s;
    S.graph = S.graph && notesState().open;
    S.mview = paneKinds()[0];
    renderSections();
    el.panes.classList.add('leaving');
    window.setTimeout(function () {
      el.panes.classList.remove('leaving');
      renderPanes();
      qsa('.pane', el.panes).forEach(function (p, i) { paneIn(p, i); });
      emitLayout();
    }, reduced() ? 0 : 120);
  }

  function openNotesPane() {
    var ns = notesState();
    if (ns.open) { if (narrow()) setMView('notes'); return; }
    var before = capture();
    ns.open = true;
    renderPanes();
    var p = notesPaneEl();
    playFlip(before);
    if (p) paneIn(p, 0);
    if (narrow()) setMView('notes');
    emitLayout();
  }

  function openNote(key) {
    var ns = notesState();
    if (ns.tabs.indexOf(key) < 0) ns.tabs.push(key);
    if (ns.tabs.length > 5) ns.tabs.shift();
    ns.active = key;
    S.graph = false;
    S.selected = notePath(key);
    renderTree();
    if (!ns.open) openNotesPane();
    else {
      var p = notesPaneEl();
      if (p) {
        fillNotes(p);
        var v = p.querySelector('.note-view');
        if (v && !reduced()) v.classList.add('enter');
      }
      if (narrow()) setMView('notes');
    }
    renderRail();
    announce(noteTitle(key));
  }

  function closeNoteTab(key) {
    var ns = notesState();
    var i = ns.tabs.indexOf(key);
    if (i < 0) return;
    ns.tabs.splice(i, 1);
    if (ns.active === key) ns.active = ns.tabs[Math.max(0, i - 1)] || null;
    if (!ns.tabs.length && S.section !== 'story') {
      var p = notesPaneEl();
      var finish = function () {
        var before = capture();
        ns.open = false;
        S.graph = false;
        renderPanes();
        playFlip(before);
        emitLayout();
      };
      if (p && !reduced()) { p.classList.add('closing'); window.setTimeout(finish, 150); }
      else finish();
      return;
    }
    var pane = notesPaneEl();
    if (pane) fillNotes(pane);
  }

  function nowTime() {
    var d = new Date();
    return ('0' + d.getHours()).slice(-2) + ':' + ('0' + d.getMinutes()).slice(-2);
  }
  function fileName(title) {
    var clean = title.replace(/[\\\/:*?"<>|]/g, '').trim();
    var base = DATE + ' ' + clean;
    var name = base + '.md';
    var n = 1;
    var taken = function (f) { return S.clips.some(function (c) { return c.file === f; }); };
    while (taken(name)) { name = base + (n === 1 ? ' copy' : ' copy ' + n) + '.md'; n++; }
    return name;
  }

  function makeClip(src) {
    S.seq++;
    var c = { id: 'c' + S.seq, src: src.id, title: src.title, quote: src.quote, url: src.url, topic: src.topic, time: nowTime() };
    c.file = fileName(src.title);
    return c;
  }

  function clipPost(id) {
    if (S.clippedPost[id]) return Promise.resolve();
    var post = postById(id);
    if (!post) return Promise.resolve();
    S.clippedPost[id] = true;
    var clip = makeClip({
      id: id, title: post.title, quote: post.text, topic: post.topic,
      url: 'https://example.com/' + post.net + '/' + post.handle.replace(/^@/, '').replace(/\./g, '-') + '/' + id.slice(1)
    });
    var card = qs('[data-post="' + id + '"]');
    var b = card && card.querySelector('.clip-btn');
    if (b) {
      b.disabled = true;
      b.classList.add('done');
      b.innerHTML = '';
      b.appendChild(svg('check'));
      b.appendChild(h('span', null, t('demo.clipped')));
    }
    return fly(card, clip);
  }

  function clipPage(p) {
    var page = t('data.page');
    var clip = makeClip({ id: 'page', title: page.title, quote: page.quote, topic: 'Hooks', url: S.url || page.url });
    return fly(p.querySelector('.bz-quote') || p, clip);
  }

  /* The card lifts, flies along an arc to the clips folder, and the folder counts up. */
  function fly(fromEl, clip) {
    var target = flightTarget();
    if (!fromEl || !target || reduced() || !fromEl.getBoundingClientRect().width) {
      landClip(clip);
      return Promise.resolve();
    }
    var ar = app.getBoundingClientRect();
    var sr = fromEl.getBoundingClientRect();
    var tr = target.getBoundingClientRect();
    var ghost = fromEl.cloneNode(true);
    ghost.removeAttribute('data-post');
    ghost.classList.add('ghost');
    ghost.style.width = sr.width + 'px';
    ghost.style.height = sr.height + 'px';
    ghost.style.left = (sr.left - ar.left) + 'px';
    ghost.style.top = (sr.top - ar.top) + 'px';
    el.fx.appendChild(ghost);
    fromEl.classList.add('lifted');
    var dx = (tr.left + Math.min(tr.width, 120) / 2) - (sr.left + sr.width / 2);
    var dy = (tr.top + tr.height / 2) - (sr.top + sr.height / 2);
    var endScale = Math.max(0.08, Math.min(0.3, 28 / sr.height));
    var arc = Math.min(140, 40 + Math.abs(dx) * 0.25);
    var landed = false;
    return new Promise(function (resolve) {
      var lift = new Spring(0, { stiffness: 320, damping: 20, precision: 0.002 });
      var go = new Spring(0, {
        stiffness: SP.flight.stiffness, damping: SP.flight.damping, precision: 0.002,
        onUpdate: function (p) {
          var q = M.clamp(p, 0, 1);
          var x = dx * p;
          var y = dy * p - arc * Math.sin(Math.PI * q) - 6 * (1 - q);
          var s = M.lerp(1.04, endScale, M.smooth(0, 1, q));
          var rot = Math.sin(Math.PI * q) * -6;
          ghost.style.transform = 'translate(' + x + 'px,' + y + 'px) rotate(' + rot + 'deg) scale(' + s + ')';
          ghost.style.opacity = String(1 - M.smooth(0.82, 1, q));
          if (!landed && p > 0.96) { landed = true; landClip(clip); resolve(); }
        },
        onRest: function () {
          if (ghost.parentNode) ghost.parentNode.removeChild(ghost);
          fromEl.classList.remove('lifted');
          if (!landed) { landed = true; landClip(clip); resolve(); }
        }
      });
      /* lift first (160 ms), then fly */
      lift.onUpdate = function (z) { ghost.style.transform = 'translateY(' + (-6 * z) + 'px) scale(' + (1 + 0.04 * z) + ')'; };
      lift.set(1);
      window.setTimeout(function () { lift.jump(1); go.set(1); }, 160);
    });
  }

  function flightTarget() {
    if (narrow()) {
      if (S.mview === 'files') return qs('.tree-folder[data-folder="clips"]');
      return qs('.sw-btn[data-view="files"]');
    }
    if (S.treeHidden) return qs('.rail-btn[data-rail="files"]');
    return qs('.tree-folder[data-folder="clips"]');
  }

  function landClip(clip) {
    S.clips.push(clip);
    S.fresh = clip.id;
    S.tree.clips = true;
    renderTree();
    renderSwitch();
    renderStatus();
    var badge = qs('.tree-folder[data-folder="clips"] .tree-badge') || qs('.sw-btn[data-view="files"] .sw-badge');
    if (badge) pop(badge, 0);
    var row = qs('.tree-row[data-clip="' + clip.id + '"]');
    if (row && !reduced()) rowIn(row);
    toast(t('demo.saved'), 'clips/' + clip.file);
    /* refresh open notes and the graph so the new clip shows up and pops in */
    var p = notesPaneEl();
    if (p && (S.graph || (notesState().active === 'n:' + clip.topic))) fillNotes(p);
    emitLayout();
    window.setTimeout(function () { if (S.fresh === clip.id) S.fresh = null; }, 1600);
  }

  function rowIn(row) {
    row.style.opacity = '0';
    var s = new Spring(0, {
      stiffness: SP.pop.stiffness, damping: 22, precision: 0.002,
      onUpdate: function (x) { row.style.opacity = String(M.clamp(x, 0, 1)); row.style.transform = 'translateX(' + ((1 - x) * -10) + 'px)'; },
      onRest: function () { row.style.opacity = ''; row.style.transform = ''; }
    });
    s.set(1);
  }

  var toastTimer = 0;
  var toastEl = null;
  function toast(label, path) {
    if (!toastEl) {
      toastEl = h('div', 'toast');
      el.fx.appendChild(toastEl);
    }
    toastEl.innerHTML = '';
    toastEl.appendChild(svg(path ? 'check' : 'media'));
    var txt = h('span', 'toast-text');
    txt.appendChild(h('span', null, label));
    if (path) txt.appendChild(h('span', 'mono toast-path', path));
    toastEl.appendChild(txt);
    announce(label + (path ? ' ' + path : ''));
    window.clearTimeout(toastTimer);
    var s = toastEl._s || (toastEl._s = new Spring(0, {
      stiffness: SP.pop.stiffness, damping: 24, precision: 0.002,
      onUpdate: function (x) {
        toastEl.style.opacity = String(M.clamp(x, 0, 1));
        toastEl.style.transform = 'translateY(' + ((1 - x) * 14) + 'px)';
      }
    }));
    s.set(1);
    toastTimer = window.setTimeout(function () { s.set(0); }, 2600);
  }

  function announce(text) { el.live.textContent = text; }

  /* ---------- the drawn cursor that plays a sample run until the visitor touches the demo ---------- */
  var auto = { stopped: reduced(), revealed: false, visible: false, cursor: null, sx: null, sy: null };

  function canRun() { return !auto.stopped && auto.revealed && auto.visible && !doc.hidden; }
  function gate() {
    return new Promise(function (resolve) {
      (function check() {
        if (auto.stopped) { resolve(false); return; }
        if (canRun()) { resolve(true); return; }
        window.setTimeout(check, 250);
      })();
    });
  }
  async function step(ms) {
    await sleep(ms);
    var ok = await gate();
    if (!ok) throw new Error('stopped');
  }

  function makeCursor() {
    var c = h('div', 'cursor');
    c.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 3.5l13 7.2-5.6 1.4-2.7 5.4z"/></svg><i class="cursor-ring"></i>';
    el.fx.appendChild(c);
    auto.cursor = c;
    var x0 = app.clientWidth * 0.72, y0 = app.clientHeight * 0.8;
    var render = function () { c.style.transform = 'translate(' + auto.sx.x + 'px,' + auto.sy.x + 'px)'; };
    auto.sx = new Spring(x0, { stiffness: SP.cursor.stiffness, damping: SP.cursor.damping, precision: 0.3, onUpdate: render });
    auto.sy = new Spring(y0, { stiffness: SP.cursor.stiffness, damping: SP.cursor.damping, precision: 0.3, onUpdate: render });
    render();
  }

  async function moveTo(target) {
    if (!target) return false;
    var ar = app.getBoundingClientRect();
    var r = target.getBoundingClientRect();
    if (!r.width) return false;
    auto.cursor.classList.add('show');
    auto.sx.set(r.left - ar.left + Math.min(r.width * 0.5, 40));
    auto.sy.set(r.top - ar.top + r.height * 0.55);
    await Promise.race([Promise.all([auto.sx.settled(), auto.sy.settled()]), sleep(1500)]);
    if (auto.stopped) throw new Error('stopped');
    return true;
  }
  async function press(target) {
    if (!(await moveTo(target))) return false;
    auto.cursor.classList.remove('press'); void auto.cursor.offsetWidth;
    auto.cursor.classList.add('press');
    await sleep(140);
    if (auto.stopped) throw new Error('stopped');
    target.click();
    return true;
  }

  function scrollInto(container, item, horizontal) {
    if (!container || !item) return;
    var opts = { behavior: 'smooth' };
    if (horizontal) opts.left = Math.max(0, item.offsetLeft - 8);
    else opts.top = Math.max(0, item.offsetTop - 12);
    container.scrollTo(opts);
  }

  async function runAuto() {
    makeCursor();
    while (!auto.stopped) {
      try {
        await step(900);
        if (S.section !== 'social') { await press(qs('.sec-chip[data-section="social"]')); await step(700); }
        if (narrow() && S.mview !== 'feeds') { await press(qs('.sw-btn[data-view="feeds"]')); await step(500); }

        var next = null;
        for (var i = 0; i < AUTO_ORDER.length; i++) if (!S.clippedPost[AUTO_ORDER[i]]) { next = AUTO_ORDER[i]; break; }
        if (!next) { resetDemo(); await step(1200); continue; }

        var card = qs('[data-post="' + next + '"]');
        if (!card) { await step(600); continue; }
        var col = card.closest('.feed');
        scrollInto(card.closest('.feeds'), col, true);
        scrollInto(card.closest('.feed-list'), card, false);
        await step(450);
        await press(card.querySelector('.clip-btn'));
        await step(1300);

        if (narrow()) { await press(qs('.sw-btn[data-view="files"]')); await step(500); }
        var c = S.clips[S.clips.length - 1];
        var row = c && qs('.tree-row[data-clip="' + c.id + '"]');
        if (row) { await press(row); await step(1500); }

        var g = qs('.pane-notes [data-tool="graph"]');
        if (g) { await press(g); await step(2600); }
      } catch (e) {
        if (auto.stopped) break;
      }
    }
    if (auto.cursor) auto.cursor.classList.remove('show');
  }

  function stopAuto() {
    if (auto.stopped) return;
    auto.stopped = true;
    if (auto.cursor) auto.cursor.classList.remove('show');
    el.hint.textContent = '';
    app.classList.remove('autoplay');
  }
  ['pointerdown', 'keydown', 'focusin', 'touchstart'].forEach(function (type) {
    app.addEventListener(type, function (e) { if (e.isTrusted) stopAuto(); }, { passive: true });
  });

  function resetDemo() {
    var keepSection = S.section;
    S = freshState();
    S.section = keepSection;
    paneEls = {};
    renderAll();
  }

  /* ---------- render all ---------- */
  function renderAll() {
    el.title.textContent = M.brand.name;
    renderSections();
    renderTree();
    renderPanes();
    if (!auto.stopped) el.hint.textContent = t('demo.auto');
    app.classList.toggle('no-tree', S.treeHidden);
    emitLayout();
  }

  /* redraw the graph when the pane changes size */
  if ('ResizeObserver' in window) {
    var ro = new ResizeObserver(function () {
      var g = qs('.graph-view');
      if (g) drawGraph(g);
    });
    ro.observe(app);
  }
  var wasNarrow = null;
  window.addEventListener('resize', function () {
    var n = narrow();
    if (n !== wasNarrow) { wasNarrow = n; emitLayout(); }
  });

  M.onLang(function () { renderAll(); });

  buildFrame();
  renderAll();
  wasNarrow = narrow();
  if (!auto.stopped) app.classList.add('autoplay');

  M.watch(app, function (on) { auto.visible = on; }, { threshold: 0.55 });

  window.MarktrDemo = {
    /* scene.js tells the demo when the window is fully shown (and usable) */
    setRevealed: function (on) {
      auto.revealed = !!on;
      app.inert = !on;
      if (on) app.removeAttribute('aria-hidden'); else app.setAttribute('aria-hidden', 'true');
    },
    el: app
  };

  if (!auto.stopped) runAuto();
  else el.hint.textContent = '';
})();
