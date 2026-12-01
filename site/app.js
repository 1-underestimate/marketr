/* app.js: builds the app's window and makes it behave like the app where the
   page needs it: sections, tabs, the View menu's theme switch, Clip in the
   Browser pane (a file in clips/, never replacing one), the note it opens, the
   graph. Exposes window.Site.app for journey.js. */
(function () {
  'use strict';
  var S = window.Site, icon = S.icon, mark = S.mark;
  var win = S.qs('#win');
  if (!win) return;

  /* The sites of an SNS Columns pane, as crates/app/src/social.rs has them. */
  var SITES = [
    { id: 'instagram', name: 'Instagram', accent: '#FF3D7F', frame: '#000000' },
    { id: 'x', name: 'X', accent: '#FFFFFF', frame: '#000000' },
    { id: 'tiktok', name: 'TikTok', accent: '#25F4EE', frame: '#121212' }
  ];
  var SECTIONS = ['Social', 'Story', 'Contents', 'Research'];
  var VIEWS = ['notebook-pen', 'clapperboard', 'images', 'calendar-days', 'square-pen', 'globe', 'smartphone', 'chart-column', 'file-output'];
  var DAY = '2026-12-01';

  var state = {
    section: 0,
    column: 0,            /* the selected SNS column */
    focus: 'social',      /* the focused pane's key */
    clips: [],            /* file names in clips/ */
    open: [],             /* notes open as tabs, by path */
    note: null,           /* the note showing */
    mode: 'preview',
    graph: false,
    fresh: null           /* the tree row to flash */
  };
  var NOTES = {
    'notes/Hooks.md': { title: 'Hooks', links: ['Formats', 'Timing'], text: { ja: '最初の 1 文で何を約束するか。', en: 'What the first sentence promises.' } },
    'notes/Formats.md': { title: 'Formats', links: ['Hooks'], text: { ja: '同じ話を、形を変えて出す。', en: 'One story, in several forms.' } },
    'notes/Timing.md': { title: 'Timing', links: [], text: { ja: 'いつ出すかより、何を先に見せるか。', en: 'What comes first matters more than when.' } },
    'notes/Launch plan.md': { title: 'Launch plan', links: ['Hooks', 'Timing'], text: { ja: '公開までの段取り。', en: 'The steps to launch.' } }
  };
  var sample = function () { return S.t('sample') || {}; };
  var esc = function (s) { return String(s).replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); };
  var stem = function (path) { return path.split('/').pop().replace(/\.md$/, ''); };

  /* ---------- the frame ---------- */
  win.innerHTML =
    '<div class="L base" style="--z:0"></div>' +
    '<header class="L menubar" style="--z:8">' +
      '<nav class="menus">' + ['File', 'View', 'Post', 'Board', 'Browser', 'Window', 'Help'].map(function (m) {
        return '<button type="button" data-menu="' + m + '">' + m + '</button>';
      }).join('') + '</nav>' +
      '<div class="menu" id="viewMenu">' +
        '<button type="button" disabled>Command Palette<kbd>Ctrl+Shift+P</kbd></button>' +
        '<button type="button" disabled>Toggle File Tree<kbd>Ctrl+B</kbd></button><hr>' +
        '<button type="button" id="themeItem">' + icon('sun-moon') + 'Toggle Light or Dark Theme</button>' +
      '</div>' +
      '<span class="wtitle" data-brand></span>' +
      '<span class="wbtns"><span>' + icon('minus') + '</span><span>' + icon('square') + '</span><span>' + icon('x') + '</span></span>' +
    '</header>' +
    '<div class="L secrow" id="secrow" style="--z:12"></div>' +
    '<div class="work">' +
      '<aside class="L rail" id="rail" style="--z:16"></aside>' +
      '<div class="cards">' +
        '<div class="slot side" style="--zs:40"><section class="L card tree" id="tree" style="--z:40"></section></div>' +
        SECTIONS.map(function (_, i) { return '<div class="panes" data-section="' + i + '"></div>'; }).join('') +
      '</div>' +
    '</div>' +
    '<footer class="L status" id="status" style="--z:8"></footer>' +
    '<div class="L toast" id="toast" style="--z:150">' + icon('info') + '<span></span></div>';
  S.qs('.wtitle', win).textContent = S.brand.name;

  var panes = S.qsa('.panes', win);
  function card(key, wide) {
    return '<div class="slot' + (wide ? ' wide' : '') + '" style="--zs:60"><section class="L card pane" data-pane="' + key + '" style="--z:60"></section></div>';
  }
  panes[0].innerHTML = card('social', true) + card('notes');
  panes[1].innerHTML = card('storyboard', true) + card('notes');
  panes[2].innerHTML = card('assets', true) + card('calendar');
  panes[3].innerHTML = card('browser', true) + card('notes');

  /* ---------- drawing ---------- */
  function tab(o) {
    return '<button type="button" class="tab' + (o.cur ? ' cur' : '') + (o.page ? ' page' : '') + '"' + (o.act ? ' data-act="' + o.act + '"' : '') + (o.accent ? ' style="--accent:' + o.accent + '"' : '') + '>' +
      (o.mark ? mark(o.mark) : icon(o.icon)) + '<span>' + esc(o.title) + '</span>' +
      (o.close ? '<i class="close" data-act="' + o.close + '">' + icon('x') + '</i>' : '') + '</button>';
  }
  var ctl = function (name, act, on) { return '<button type="button" class="ctl' + (on ? ' on' : '') + '" data-act="' + act + '">' + icon(name) + '</button>'; };

  /* As many columns show as fit at their least width, from the selected one
     (social::window in the app). */
  function shownColumns(el) {
    var least = parseFloat(getComputedStyle(win).getPropertyValue('--social-column-min-width')) || 340;
    var fit = Math.max(1, Math.min(SITES.length, Math.floor((el.clientWidth || 700) / least)));
    var from = Math.min(state.column, SITES.length - fit);
    return SITES.slice(from, from + fit);
  }
  function drawSocial(el) {
    var posts = sample().posts || [];
    var cols = shownColumns(el);
    el.innerHTML =
      '<div class="strip">' + SITES.map(function (s, i) {
        return tab({ mark: s.id, accent: s.accent, title: s.name, cur: i === state.column, page: true, act: 'column:' + i, close: 'noop' });
      }).join('') + ctl('plus', 'noop') + '<span class="grow"></span>' + ctl('x', 'noop') + '</div>' +
      '<div class="body"><div class="columns">' + cols.map(function (s) {
        var n = SITES.indexOf(s);
        var mine = [0, 1, 3, 4, 2, 5].map(function (k) { return posts[(n * 2 + k) % posts.length]; });
        return '<div class="col" style="--frame:' + s.frame + ';--accent:' + s.accent + '">' +
          '<div class="col-head">' + mark(s.id) + s.name + '<span class="tools">' + icon('arrow-left') + icon('rotate-cw') + icon('house') + '</span></div>' +
          '<div class="feed">' + mine.map(function (p, k) {
            return p ? '<div class="post"><span class="av" style="--av:hsl(' + ((n * 97 + k * 53) % 360) + ' 28% 46%)"></span><b>' + esc(p[0]) + '<i>' + esc(p[1]) + '</i></b><p>' + esc(p[2]) + '</p>' +
              (k % 3 === 0 ? '<div class="media">' + icon('play') + '</div>' : '') + '</div>' : '';
          }).join('') + '</div></div>';
      }).join('') + '</div></div>';
  }
  function drawBrowser(el) {
    var a = sample();
    el.innerHTML =
      '<div class="strip">' + tab({ icon: 'globe', title: a.article || '', cur: true, page: true, close: 'noop' }) + ctl('plus', 'noop') + '</div>' +
      '<div class="body"><div class="toolbar">' +
        '<span class="tb dim">' + icon('arrow-left') + '</span><span class="tb dim">' + icon('arrow-right') + '</span>' +
        '<span class="tb">' + icon('rotate-cw') + '</span><span class="tb">' + icon('lock') + '</span>' +
        '<div class="addr">https://' + esc(a.site || '') + '/hooks</div><span class="profile">Main</span>' +
        '<button type="button" class="clipbtn" id="clipBtn" data-act="clip">' + icon('bookmark') + 'Clip</button>' +
        '<span class="tb">' + icon('ellipsis-vertical') + '</span></div>' +
      '<div class="webpage"><small>' + esc(a.site || '') + '</small><h1>' + esc(a.article || '') + '</h1>' +
        '<p>' + esc(a.lead || '') + '</p><p><mark id="selection">' + esc(a.quote || '') + '</mark></p><p>' + esc(a.rest || '') + '</p></div></div>';
  }
  function clipText(path) {
    var a = sample();
    return { title: a.article || '', quote: a.quote || '', url: 'https://' + (a.site || '') + '/hooks', path: path };
  }
  function noteHtml(path) {
    var lang = S.lang();
    if (path.indexOf('clips/') === 0) {
      var c = clipText(path);
      if (state.mode === 'edit') {
        return '<pre>---\ntype: clip\nurl: "' + esc(c.url) + '"\ntitle: "' + esc(c.title) + '"\nclipped: ' + DAY + 'T10:24:00+10:30\n---\n\n# ' + esc(c.title) + '\n\n&gt; ' + esc(c.quote) + '\n\n[' + esc(c.title) + '](' + esc(c.url) + ')</pre>';
      }
      return '<h1>' + esc(c.title) + '</h1><blockquote>' + esc(c.quote) + '</blockquote><p><a>' + esc(c.title) + '</a></p>';
    }
    var n = NOTES[path];
    var links = n.links.map(function (l) { return '[[' + l + ']]'; }).join(' ');
    if (state.mode === 'edit') return '<pre># ' + esc(n.title) + '\n\n' + esc(n.text[lang]) + '\n\n' + esc(links) + '</pre>';
    var back = Object.keys(NOTES).filter(function (p) { return NOTES[p].links.indexOf(n.title) >= 0; });
    return '<h1>' + esc(n.title) + '</h1><p>' + esc(n.text[lang]) + '</p><p>' +
      n.links.map(function (l) { return '<span class="wl" data-act="open:notes/' + l + '.md">' + esc(l) + '</span>'; }).join('　') + '</p>' +
      (back.length ? '<div class="back">Linked from ' + back.map(function (p) { return '<span class="wl" data-act="open:' + p + '">' + esc(NOTES[p].title) + '</span>'; }).join(', ') + '</div>' : '');
  }
  function graphHtml() {
    /* Fixed places: the app lays the graph out itself; here it only has to read well. */
    var at = { Hooks: [34, 40], Formats: [66, 28], Timing: [62, 68], 'Launch plan': [30, 76] };
    var out = '';
    Object.keys(NOTES).forEach(function (p) {
      NOTES[p].links.forEach(function (l) {
        var a = at[NOTES[p].title], b = at[l];
        out += '<line x1="' + a[0] + '%" y1="' + a[1] + '%" x2="' + b[0] + '%" y2="' + b[1] + '%"/>';
      });
    });
    Object.keys(at).forEach(function (k) {
      out += '<g><circle cx="' + at[k][0] + '%" cy="' + at[k][1] + '%" r="3.5"/><text x="' + at[k][0] + '%" y="' + at[k][1] + '%" dx="9" dy="4">' + esc(k) + '</text></g>';
    });
    /* A fresh clip links to nothing yet: it stands apart until a note names it. */
    state.clips.forEach(function (name, i) {
      var x = 82 - i * 9, y = 50 + i * 12;
      out += '<g class="in"><circle class="new" cx="' + x + '%" cy="' + y + '%" r="4"/><text x="' + x + '%" y="' + y + '%" dx="-9" dy="4" text-anchor="end">' + esc(name.replace(/\.md$/, '').slice(11, 25)) + '…</text></g>';
    });
    return '<div class="graph"><svg>' + out + '</svg></div>';
  }
  function drawNotes(el) {
    var tabs = state.open.map(function (p) {
      return tab({ icon: 'notebook-pen', title: stem(p), cur: p === state.note, page: true, act: 'show:' + p, close: 'close:' + p });
    }).join('') || tab({ icon: 'notebook-pen', title: 'Notes', cur: true });
    var body;
    if (state.graph) body = graphHtml();
    else if (state.note) {
      body = '<div class="note-head"><span>' + esc(stem(state.note)) + '.md</span><span>Saved</span></div><div class="note">' + noteHtml(state.note) + '</div>';
    } else {
      body = '<div class="note empty"><h1>Notes</h1>No note is open in this tab<table>' +
        '<tr><td>Click a file</td><td>Open a Markdown or text file from the file tree</td></tr>' +
        '<tr><td>Ctrl+N</td><td>Create a note</td></tr><tr><td>Ctrl+E</td><td>Switch a note between editing and its preview</td></tr>' +
        '<tr><td>Ctrl+G</td><td>Show the graph</td></tr></table></div>';
    }
    el.innerHTML = '<div class="strip">' + tabs + ctl('plus', 'noop') + '<span class="grow"></span>' +
      (state.note && !state.graph ? ctl(state.mode === 'edit' ? 'eye' : 'pencil', 'mode') : '') + ctl('waypoints', 'graph', state.graph) + '</div>' +
      '<div class="body">' + body + '</div>';
    if (state.graph) window.setTimeout(function () { S.qsa('.graph g.in', el).forEach(function (g) { g.classList.remove('in'); }); }, 60);
  }
  function drawPlaceholder(el, iconName, title, sub) {
    el.innerHTML = '<div class="strip">' + tab({ icon: iconName, title: title, cur: true, close: 'noop' }) + '</div><div class="body"><div class="ph"><h3>' + title + '</h3><p>' + sub + '</p>' +
      '<div class="grid">' + [1, 2, 3, 4, 5, 6].map(function (n) { return '<div class="panel"><b>Panel ' + n + '</b><i></i><i></i></div>'; }).join('') + '</div></div></div>';
  }
  function drawTree() {
    var row = function (depth, ic, name, act, sel, fresh) {
      return '<button type="button" class="row' + (sel ? ' sel' : '') + (fresh ? ' fresh' : '') + '" style="--depth:' + depth + '"' + (act ? ' data-act="' + act + '"' : '') +
        (ic === 'folder-open' && name === 'clips' ? ' id="clipsRow"' : '') + '>' + icon(ic) + '<span>' + esc(name) + '</span></button>';
    };
    var out = row(0, 'folder', 'assets') + row(0, 'folder-open', 'clips');
    state.clips.forEach(function (name) {
      var p = 'clips/' + name;
      out += row(1, 'file', name, 'open:' + p, p === state.note, p === state.fresh);
    });
    out += row(0, 'folder', 'inbox') + row(0, 'folder-open', 'notes');
    Object.keys(NOTES).forEach(function (p) { out += row(1, 'file', p.split('/')[1], 'open:' + p, p === state.note); });
    out += row(0, 'folder', 'posts') + row(0, 'file', 'README.md');
    S.qs('#tree').innerHTML = '<div class="tree-head"><b>' + esc(S.brand.workspace) + '</b>' +
      ['file-plus', 'folder-plus', 'refresh-cw', 'list-collapse', 'panel-left'].map(function (n) { return '<button type="button" tabindex="-1">' + icon(n) + '</button>'; }).join('') +
      '</div><div class="rows">' + out + '</div>';
    state.fresh = null;
  }
  function drawChrome() {
    S.qs('#secrow').innerHTML = SECTIONS.map(function (name, i) {
      return '<button type="button" class="chip' + (i === state.section ? ' on' : '') + '" data-act="section:' + i + '"><span class="badge">' + (i + 1) + '</span>' + name + '</button>';
    }).join('') + '<span class="add">' + icon('plus') + '</span>';
    var active = { social: 'smartphone', notes: 'notebook-pen', browser: 'globe', storyboard: 'clapperboard', assets: 'images', calendar: 'calendar-days' }[state.focus];
    S.qs('#rail').innerHTML = '<button type="button" tabindex="-1">' + icon('panel-left') + '</button><button type="button" class="shown" tabindex="-1">' + icon('folder-tree') + '</button><hr>' +
      VIEWS.map(function (v) { return '<button type="button" tabindex="-1"' + (v === active ? ' class="on"' : '') + '>' + icon(v) + '</button>'; }).join('');
    var titles = { social: 'SNS Columns', notes: 'Notes', browser: 'Browser', storyboard: 'Storyboard', assets: 'Asset Library', calendar: 'Content Calendar' };
    S.qs('#status').innerHTML = '<span class="dot"></span>' + SECTIONS[state.section] + ' · 2 panes<span class="right"><span>' + titles[state.focus] + '</span><span>' + esc(S.brand.version) + '</span>' +
      '<span class="tg"><span>' + icon('panel-bottom') + '</span><span>' + icon('panel-right') + '</span></span></span>';
  }
  function draw() {
    drawChrome();
    drawTree();
    panes.forEach(function (p, i) { p.classList.toggle('on', i === state.section); });
    S.qsa('.pane', panes[state.section]).forEach(function (el) {
      var key = el.getAttribute('data-pane');
      el.classList.toggle('focus', key === state.focus);
      if (key === 'social') drawSocial(el);
      else if (key === 'browser') drawBrowser(el);
      else if (key === 'notes') drawNotes(el);
      else if (key === 'storyboard') drawPlaceholder(el, 'clapperboard', 'Storyboard', 'Whiteboard with storyboard and photography templates');
      else if (key === 'assets') drawPlaceholder(el, 'images', 'Asset Library', 'Images and videos with thumbnails and tags');
      else drawPlaceholder(el, 'calendar-days', 'Content Calendar', 'Posts planned by day');
    });
  }

  /* ---------- behaviour ---------- */
  var toast = S.qs('#toast'), toastTimer = 0;
  function notify(text) {
    S.qs('span', toast).textContent = text;
    toast.classList.add('on');
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () { toast.classList.remove('on'); }, 4200);
  }
  function setSection(i) {
    state.section = i;
    state.focus = ['social', 'storyboard', 'assets', 'browser'][i];
    draw();
  }
  function open(path) {
    if (state.open.indexOf(path) < 0) state.open.push(path);
    state.note = path; state.graph = false; state.mode = 'preview';
    if (!S.qs('.pane[data-pane="notes"]', panes[state.section])) state.section = 0;
    state.focus = 'notes';
    draw();
  }
  /* What Clip does in the app: a file named after the day and the page's
     title, with "copy" added when the name is taken (Workspace::save_clip). */
  function clip() {
    var title = (sample().article || 'Clip').replace(/[\\/:*?"<>|#^\[\]]/g, '').trim();
    var base = DAY + ' ' + title, name = base + '.md', n = 1;
    while (state.clips.indexOf(name) >= 0) { n += 1; name = base + (n === 2 ? ' copy' : ' copy ' + (n - 1)) + '.md'; }
    state.clips.push(name);
    state.fresh = 'clips/' + name;
    notify('Saved the clip to clips/' + name + ' and copied it as Markdown.');
    open('clips/' + name);
    return name;
  }
  function act(name, arg) {
    if (name === 'section') setSection(Number(arg));
    else if (name === 'column') { state.column = Number(arg); state.focus = 'social'; draw(); }
    else if (name === 'open' || name === 'show') open(arg);
    else if (name === 'close') {
      state.open = state.open.filter(function (p) { return p !== arg; });
      if (state.note === arg) state.note = state.open[state.open.length - 1] || null;
      draw();
    } else if (name === 'mode') { state.mode = state.mode === 'edit' ? 'preview' : 'edit'; draw(); }
    else if (name === 'graph') { state.graph = !state.graph; state.focus = 'notes'; draw(); }
    else if (name === 'clip') { clip(); }
  }
  win.addEventListener('click', function (e) {
    var menu = S.qs('#viewMenu'), viewBtn = S.qs('[data-menu="View"]', win);
    var onView = e.target.closest('[data-menu="View"]');
    menu.classList.toggle('open', !!onView && !menu.classList.contains('open'));
    viewBtn.classList.toggle('open', menu.classList.contains('open'));
    if (e.target.closest('#themeItem')) { S.setTheme(S.theme() === 'dark' ? 'light' : 'dark'); return; }
    var el = e.target.closest('[data-act]');
    if (el) {
      var parts = el.getAttribute('data-act').split(':');
      act(parts[0], parts.slice(1).join(':'));
      e.stopPropagation();
      return;
    }
    var pane = e.target.closest('.pane');
    if (pane && pane.getAttribute('data-pane') !== state.focus) { state.focus = pane.getAttribute('data-pane'); draw(); }
  });
  win.addEventListener('keydown', function (e) {
    if (e.ctrlKey && (e.key === 'e' || e.key === 'E') && state.note) { e.preventDefault(); act('mode'); }
    if (e.ctrlKey && (e.key === 'g' || e.key === 'G')) { e.preventDefault(); act('graph'); }
  });
  S.onLang(draw);
  draw();

  S.app = {
    state: state, draw: draw, setSection: setSection, open: open, clip: clip, act: act,
    pane: function (key) { return S.qs('.pane[data-pane="' + key + '"]', panes[state.section]); }
  };
})();
