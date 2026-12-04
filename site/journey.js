/* journey.js: the scroll drives a camera. On load the window assembles
   itself from its pieces and lies flat, usable. On scroll it leans back onto
   a board and unfolds into its layers; then, one part at a time, a copy of
   the part stands beside the window and the caption speaks from that copy.
   There is one place for the copy: the first flies out of its part, the
   later ones fade in at the same place, so the eye never has to chase anything. At the
   end the copy goes home and the window folds flat again.
   Tune: STAND (where the copy stands), SHOTS (angle and lens per figure),
   STAGGER and HINGE (the unfolding), LAG (how the camera follows). */
(function () {
  'use strict';
  var S = window.Site, app = S.app;
  var journey = S.qs('#journey'), stage = S.qs('#stage'), rig = S.qs('#rig'), win = S.qs('#win');
  if (!journey || !app) return;
  var board = S.qs('#board'), glow = S.qs('#glow'), veil = S.qs('#veil'), under = S.qs('#under'), links = S.qs('#links');
  var caption = S.qs('#caption'), leader = S.qs('#leader'), line = S.qs('#leaderLine'), end = S.qs('#leaderEnd');
  var descriptor = S.qs('#descriptor'), closing = S.qs('#closing'), cue = S.qs('#cue');
  var problem = S.qs('#problem'), endcard = S.qs('#endcard'), words = [], endAt = -1;
  var W = 1440, H = 900, NS = 'http://www.w3.org/2000/svg';

  var still = S.reduced || window.innerWidth < 900;
  document.documentElement.classList.toggle('still', still);

  /* Experimental effects, on trial. Off unless ?fx=1 is added to the address: the owner found them poor as they are.
     12 heat afterimage: what moved leaves a pink trail with a blue bleed.
     13 time streaks: vertical lines of light where a copy lands.
     14 flowing stripes: pale blue stripes run through a copy as it lands, and
        a red ellipse follows whatever is moving. */
  var FX = /[?&]fx=1/.test(window.location.search) && !S.reduced;
  var overlay = document.createElement('div');
  overlay.className = 'fx';
  stage.appendChild(overlay);
  var tracker = document.createElement('div');
  tracker.className = 'track';
  overlay.appendChild(tracker);
  function ghost(host, transform, w, h) {         /* 12 */
    if (!FX || host.querySelectorAll(':scope > .ghost').length > 14) return;
    var g = document.createElement('div');
    g.className = 'ghost';
    g.style.width = w + 'px'; g.style.height = h + 'px'; g.style.transform = transform;
    g.addEventListener('animationend', function () { g.remove(); });
    host.appendChild(g);
  }
  function streaks(el) {                           /* 13 */
    if (!FX) return;
    var r = el.getBoundingClientRect(), st = stage.getBoundingClientRect();
    for (var n = 0; n < 7; n++) {
      var l = document.createElement('i');
      l.className = 'streak';
      l.style.left = (r.left - st.left + r.width * (n + Math.random()) / 7).toFixed(1) + 'px';
      l.style.top = (r.top - st.top - 150 - Math.random() * 120).toFixed(1) + 'px';
      l.style.height = (r.height * .7 + 220 + Math.random() * 160).toFixed(1) + 'px';
      l.style.animationDelay = (n * 45) + 'ms';
      l.addEventListener('animationend', function (e) { e.target.remove(); });
      overlay.appendChild(l);
    }
  }
  function track(el) {                             /* 14: the red ellipse */
    if (!FX || !el) { tracker.style.opacity = '0'; return; }
    var r = el.getBoundingClientRect(), st = stage.getBoundingClientRect();
    tracker.style.opacity = '1';
    tracker.style.width = (r.width * 1.25 + 40).toFixed(1) + 'px'; tracker.style.height = (r.height * 1.25 + 40).toFixed(1) + 'px';
    tracker.style.transform = 'translate(' + (r.left - st.left - r.width * .125 - 20).toFixed(1) + 'px,' + (r.top - st.top - r.height * .125 - 20).toFixed(1) + 'px)';
  }
  var moving = null;                               /* the thing in flight, if any */

  /* ---------- the stand: the one place beside the window where a copy shows ---------- */
  var STAND = { x: 1993, y: 450, z: 150 };      /* its centre, in the window's own plane */
  var BASE = [[706, 788], [600, 430], [422, 788], [1440, 900], [1440, 900]];
  var SCALE = [1, 1, 1, .5, .5];                /* the folder and the whole window are shown at half size */
  function size(i) { return { w: BASE[i][0] * SCALE[i], h: BASE[i][1] * SCALE[i] }; }
  var DETAILS = BASE.map(function (b, i) { var z = size(i); return { x: STAND.x - z.w / 2, y: STAND.y - z.h / 2, z: STAND.z, scale: SCALE[i] }; });
  /* The camera keeps the same subject (window on the left, stand on the
     right) and only changes how it looks at it: rx is how far it leans back,
     rz which way it is turned, persp the lens (small is close and wide,
     strong perspective). dx: how far it drifts sideways during a figure. */
  var SHOTS = [
    { rx: 66, rx2: 53, rz: -27, rz2: -9, dx: 170, persp: 1300 },
    { rx: 54, rx2: 51, rz: -11, rz2: -17, dx: 60, persp: 1700 },
    { rx: 51, rx2: 56, rz: -18, rz2: -10, dx: 60, persp: 1500 },
    { rx: 56, rx2: 52, rz: -9, rz2: -19, dx: 60, persp: 1900 },
    { rx: 52, rx2: 55, rz: -20, rz2: -12, dx: 60, persp: 1600 }
  ];
  var SPAN = [[.115, .195], [.22, .3], [.325, .405], [.435, .525], [.555, .645]];   /* each figure's share of the scroll */
  var LAND = .66;        /* from here the copy goes home and the window folds flat */
  var CLOSE = .725;       /* from here the flat window turns into the closing card */
  var LAG = 6.5;          /* how quickly the camera catches the scroll (1/s) */
  var STAGGER = .075;     /* each layer starts to lift this much later than the one before */
  var HINGE = 15;         /* degrees a pane swings while it unfolds */
  var SLOT = { x: .05, y: .6 };   /* where the caption plate sits, as shares of the viewport */
  var ENTRY = .075;       /* the first share of the scroll: a photograph of the app turns into the working copy */

  var FLAT = { rx: 0, rz: 0, s: 1, px: 720, py: 450, tx: .5, ty: .478, lift: 0, rise: 0, persp: 4200 };
  function key(at, fig, o) { var k = { at: at, fig: fig }; for (var n in FLAT) k[n] = o && o[n] != null ? o[n] : FLAT[n]; return k; }
  function shot(i, late) {
    var sh = SHOTS[i];
    return { rx: late ? sh.rx2 : sh.rx, rz: late ? sh.rz2 : sh.rz, s: 1.02, px: STAND.x + (late ? sh.dx : -sh.dx), py: STAND.y, tx: .6, ty: .5, lift: 1, persp: sh.persp };
  }
  var OVER = { rx: 58, rz: -26, s: .9, tx: .5, ty: .52, lift: 1, persp: 1700 };
  /* How the page first appears: its pieces apart, seen from the side, before they come together. */
  var APART = key(0, -1, { rx: 60, rz: -34, s: .72, tx: .5, ty: .54, lift: 1, persp: 1500 });
  var KEYS = [key(0, -1), key(.028, -1), key(.088, -1, OVER)];
  SPAN.forEach(function (sp, i) { KEYS.push(key(sp[0], i, shot(i, false)), key(sp[1], -1, shot(i, true))); });
  /* The end has no cut: the camera goes into the orange of the active section
     chip until it fills the screen, and that orange is the closing card. */
  var ZOOM = 64;
  KEYS.push(key(LAND, -1, OVER), key(.695, -1), key(1, -1));

  var vw = 0, vh = 0, fit = 1;
  function measure() {
    vw = stage.clientWidth; vh = window.innerHeight;
    fit = still ? (vw - 24) / W : Math.min((vw - 56) / W, (vh - 76) / H);
    if (still) {
      stage.style.height = Math.ceil(H * fit + 24) + 'px';
      rig.style.transformOrigin = '0 0';
      rig.style.transform = 'translate(12px, 12px) scale(' + fit.toFixed(4) + ')';
    } else placeEntry();
  }

  /* ---------- the way in: a photograph of the app turns into the working copy ----------
     The photograph lies exactly where the copy lies. A band of particles crosses it from the left:
     ahead of the band the photograph is still there, behind it the copy already is, and can be pressed.
     The particles take their colours from two small pictures: the photograph (shots.js) and the copy
     as it first shows (copy-sample.js, made by tools/copy-sample.ps1). Without them, or without WebGL,
     the copy is simply there.
     Tune: ENTRY (the scroll it takes), FLY (a small one is a narrow band). */
  var entry = S.qs('#entry'), entryPhoto = S.qs('#entryPhoto'), entryGround = S.qs('#entryGround'), entryFx = S.qs('#entryFx');
  var KX = .84, KY = .06, WAIT = .74, FLY = .26, EDGE = .012, ECOLS = 240, EROWS = 150, BLEED = 1.44;
  var entryPoints = still || !entry ? null : S.Points(entryFx), entryData = null, entryFor = '', entryState = -1, entryDrew = false;
  function placeEntry() {       /* where the window lies while it is flat */
    if (!entry) return;
    var w = W * fit, h = H * fit, x = FLAT.tx * vw - FLAT.px * fit, y = FLAT.ty * vh - FLAT.py * fit;
    [entryPhoto, entryGround].forEach(function (el) {
      el.style.left = x.toFixed(1) + 'px'; el.style.top = y.toFixed(1) + 'px'; el.style.width = w.toFixed(1) + 'px'; el.style.height = h.toFixed(1) + 'px';
    });
    entryFx.style.left = (x - w * (BLEED - 1) / 2).toFixed(1) + 'px'; entryFx.style.top = (y - h * (BLEED - 1) / 2).toFixed(1) + 'px';
    entryFx.style.width = (w * BLEED).toFixed(1) + 'px'; entryFx.style.height = (h * BLEED).toFixed(1) + 'px';
    if (entryPoints) entryPoints.fit();
    entryState = -1;
  }
  function loadEntry() {        /* the photograph of the page's own theme, and the two pictures the particles are coloured from */
    if (!entry) return;
    var theme = S.theme(), name = theme === 'dark' ? 'story-dark' : 'story', shots = window.SHOTS, copy = window.COPY_SAMPLE;
    entryPhoto.src = 'assets/shots/' + name + '.png';
    entryData = null; entryFor = theme; entryState = -1;
    if (!entryPoints || !shots || !copy || !shots.samples[name] || !copy[theme]) return;
    S.sample(shots.samples[name], ECOLS, EROWS, function (a) {
      S.sample(copy[theme], ECOLS, EROWS, function (b) {
        if (a && b && entryFor === theme) { entryData = S.morph(a, b, ECOLS, EROWS, KX, KY, 23); entryState = -1; }
      });
    });
  }
  S.onTheme(loadEntry);
  loadEntry();
  function drawEntry(raw) {
    if (!entry) return;
    var t = S.clamp(raw / ENTRY, 0, 1);
    if (t >= 1 || !entryData || !entryPoints || !entryPoints.ok) {
      if (entryState !== 0) {
        entryState = 0;
        entry.style.visibility = 'hidden'; win.style.clipPath = '';
        if (entryDrew) { entryPoints.clear(); entryDrew = false; }
      }
      return;
    }
    entry.style.visibility = 'visible';
    if (t <= 0) {               /* not begun: the photograph, untouched */
      if (entryState !== 2) {
        entryState = 2;
        entryPhoto.style.clipPath = 'none'; entryGround.style.clipPath = 'polygon(0 0, 0 0, 0 0)'; win.style.clipPath = 'polygon(0 0, 0 0, 0 0)';
        if (entryDrew) { entryPoints.clear(); entryDrew = false; }
      }
      return;
    }
    entryState = 1;
    var ahead = t / WAIT + EDGE, behind = (t - FLY) / WAIT - .1 - EDGE;
    var a0 = (ahead / KX * 100).toFixed(2), a1 = ((ahead - KY) / KX * 100).toFixed(2), b0 = (behind / KX * 100).toFixed(2), b1 = ((behind - KY) / KX * 100).toFixed(2);
    entryPhoto.style.clipPath = 'polygon(' + a0 + '% 0, 101% 0, 101% 100%, ' + a1 + '% 100%)';
    entryGround.style.clipPath = 'polygon(' + b0 + '% 0, 101% 0, 101% 100%, ' + b1 + '% 100%)';
    win.style.clipPath = 'polygon(0 0, ' + b0 + '% 0, ' + b1 + '% 100%, 0 100%)';
    entryPoints.set(entryData);
    entryPoints.draw({ mode: 0, t: t, scatter: .085, seed: 1.3, sweep: [KX, KY, WAIT, FLY], time: clock, size: W * fit / ECOLS * 1.16, scale: [1 / BLEED, 1 / BLEED], ratio: W / H });
    entryDrew = true;
  }
  function place(el) {          /* an element's place in the window's own plane, before any lean */
    var x = 0, y = 0, w = el.offsetWidth, h = el.offsetHeight;
    while (el && el !== win && el !== rig) { x += el.offsetLeft; y += el.offsetTop; el = el.offsetParent; }
    return { x: x, y: y, w: w, h: h };
  }

  /* ---------- captions ---------- */
  function figures() { return S.t('figures') || []; }
  function num(i) { return 'STEP ' + (i + 1) + ' / ' + figures().length; }
  function drawPlates() {
    S.qs('#plates').innerHTML = figures().map(function (f, i) {
      return '<article><div class="cap-num">' + num(i) + '</div><h2 class="cap-title"></h2><p class="cap-body"></p></article>';
    }).join('');
    S.qsa('#plates article').forEach(function (a, i) {
      S.qs('.cap-title', a).textContent = figures()[i].title;
      S.qs('.cap-body', a).textContent = figures()[i].body;
    });
  }
  var shown = -2;
  function setCaption(i) {
    if (i === shown || i < 0) return;
    shown = i;
    var f = figures()[i] || {};
    S.qs('#capNum').textContent = num(i);
    S.qs('#capTitle').textContent = f.title || '';
    S.qs('#capBody').textContent = f.body || '';
  }
  function drawUnder() {
    var rows = [['dir', 'clips/']];
    app.state.clips.forEach(function (n) { rows.push(['new', n]); });
    rows.push(['dir', 'notes/'], ['', 'Hooks.md'], ['', 'Formats.md'], ['', 'Timing.md'], ['', 'Launch plan.md'], ['dir', 'assets/'], ['dir', 'inbox/'], ['dir', 'posts/'], ['', 'README.md']);
    under.innerHTML = '<h4></h4><ul>' + rows.map(function (r) {
      return '<li class="' + r[0] + '">' + S.icon(r[0] === 'dir' ? 'folder' : 'file') + '<span></span></li>';
    }).join('') + '</ul>';
    S.qs('h4', under).textContent = S.brand.workspace + '/';
    S.qsa('li span', under).forEach(function (el, i) { el.textContent = rows[i][1]; });
  }

  /* ---------- the unfolding: every layer lifts on its own spring, one after another ---------- */
  var layers = S.qsa('.L', win).filter(function (el) { return !el.classList.contains('base'); }).map(function (el, i) {
    var host = el.classList.contains('card') ? el.parentNode : el;
    var pane = el.classList.contains('pane'), dir = i % 2 ? -1 : 1;
    return {
      from: Math.min(i, 7) * STAGGER, to: Math.min(i, 7) * STAGGER + (1 - 7 * STAGGER),
      spring: new S.Spring(0, { stiffness: 130, damping: 12.5, precision: .002, onUpdate: function (v) {
        host.style.setProperty('--lift', v.toFixed(3));
        if (pane) host.style.setProperty('--hinge', (-Math.sin(Math.PI * S.clamp(v, 0, 1)) * HINGE * (dir > 0 ? 1 : .6)).toFixed(2));
      } })
    };
  });
  function unfold(lift) {
    layers.forEach(function (l) {
      var want = S.smooth(l.from, l.to, lift);
      if (want < .004) want = 0; else if (want > .996) want = 1;
      if (want !== l.spring.target && (Math.abs(want - l.spring.target) > .004 || want === 0 || want === 1)) l.spring.set(want);
    });
  }

  /* ---------- the copies ---------- */
  function strip(node) {        /* a copy is not a layer of the window and owns no ids */
    [node].concat(S.qsa('*', node)).forEach(function (el) { el.removeAttribute('id'); el.classList.remove('L'); el.removeAttribute('data-act'); });
    return node;
  }
  function clipSource() {
    var a = S.t('sample') || {}, name = app.state.clips[0] || '2026-12-01 ' + (a.article || '') + '.md';
    var el = document.createElement('div');
    el.className = 'filecard';
    el.innerHTML = '<b></b><pre><i>---</i>\ntype: clip\nurl: "https://' + (a.site || '') + '/hooks"\ntitle: "<span class="t"></span>"\nclipped: 2026-12-01T10:24:00+10:30\n<i>---</i>\n\n# <span class="t"></span>\n\n&gt; <span class="q"></span></pre>';
    S.qs('b', el).textContent = 'clips/' + name;
    S.qsa('.t', el).forEach(function (t) { t.textContent = a.article || ''; });
    S.qs('.q', el).textContent = a.quote || '';
    return el;
  }
  var SOURCES = [
    function () { return app.pane('social'); },
    function () { return S.qs('#clipsRow'); },
    function () { return app.pane('notes'); },
    function () { return S.qs('#tree'); },
    function () { return S.qs('.base', win); }
  ];
  function content(i) {
    var el;
    if (i === 0 || i === 2) { el = strip(app.pane(i === 0 ? 'social' : 'notes').cloneNode(true)); el.classList.add('focus'); }
    else if (i === 1) el = clipSource();
    else if (i === 3) el = strip(under.cloneNode(true));
    else {
      el = document.createElement('div');
      el.className = 'win skin ' + (S.theme() === 'dark' ? 'theme-light' : 'theme-dark');
      S.qsa(':scope > *', win).forEach(function (c) { if (!/toast|fly|aura|detail/.test(c.className)) el.appendChild(strip(c.cloneNode(true))); });
    }
    return el;
  }
  var details = DETAILS.map(function (d, i) { return { i: i, el: null, shadow: null, on: false, p: 0, spring: null, from: null }; });
  function build(dt) {
    var d = DETAILS[dt.i], z = size(dt.i), src = SOURCES[dt.i]();
    if (!src) return false;
    dt.from = place(src);
    var el = document.createElement('div');
    el.className = 'detail skin';
    el.innerHTML = '<div class="d-body" style="width:' + z.w + 'px;height:' + z.h + 'px"><div class="d-inner" style="width:' + (z.w / d.scale) + 'px;height:' + (z.h / d.scale) + 'px;transform:scale(' + d.scale + ')"></div></div>';
    S.qs('.d-inner', el).appendChild(content(dt.i));
    ((S.t('tags') || [])[dt.i] || []).forEach(function (text) {
      var tag = document.createElement('span');
      tag.className = 'tag'; tag.textContent = text; el.appendChild(tag);
    });
    var sh = document.createElement('div');
    sh.className = 'd-shadow';
    sh.style.width = z.w + 'px'; sh.style.height = z.h + 'px';
    rig.appendChild(sh); rig.appendChild(el);
    dt.el = el; dt.shadow = sh;
    dt.spring = new S.Spring(0, { stiffness: 80, damping: 12.5, precision: .003, onUpdate: function (p) { dt.p = p; pose(dt); },
      onRest: function (p) { if (p < .01 && dt.el) { dt.el.remove(); dt.shadow.remove(); dt.el = dt.shadow = null; } } });
    return true;
  }
  /* A copy either leaves its part, arcs over the board and lands on the
     stand (the first one, and the last one going home), or turns in place
     like a page (one copy giving way to the next). */
  function pose(dt) {
    if (!dt.el) return;
    var d = DETAILS[dt.i], z = size(dt.i), f = dt.from, p = dt.p, q = S.clamp(p, 0, 1);
    if (dt.turn) {
      /* In place: it only fades, with no turning (turning flickered and hid what the copy says). */
      dt.el.style.transform = 'translate3d(' + d.x.toFixed(1) + 'px,' + d.y.toFixed(1) + 'px,' + d.z + 'px)';
      dt.el.style.opacity = q.toFixed(3);
      dt.shadow.style.transform = 'translate3d(' + (d.x + 26).toFixed(1) + 'px,' + (d.y + 44).toFixed(1) + 'px,-3px)';
      dt.shadow.style.opacity = q.toFixed(3);
    } else {
      var k = S.lerp(Math.min(f.w / z.w, f.h / z.h, 1), 1, p);
      var x = S.lerp(f.x, d.x, p), y = S.lerp(f.y, d.y, p), zz = S.lerp(70, d.z, p) + Math.sin(Math.PI * q) * 240;
      dt.el.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + y.toFixed(1) + 'px,' + zz.toFixed(1) + 'px) rotateZ(' + ((1 - p) * -7).toFixed(2) + 'deg) scale(' + k.toFixed(4) + ')';
      dt.el.style.opacity = S.clamp(p * 5, 0, 1).toFixed(3);
      dt.shadow.style.transform = 'translate3d(' + (x + 26).toFixed(1) + 'px,' + (y + 44).toFixed(1) + 'px,-3px) scale(' + k.toFixed(4) + ')';
      dt.shadow.style.opacity = (q * (1 - Math.sin(Math.PI * q) * .55)).toFixed(3);
      var flight = dt.spring && dt.spring.active && q > .04 && q < .93;
      if (flight && Math.abs(p - (dt.ghostAt || 0)) > .075) { dt.ghostAt = p; ghost(rig, dt.el.style.transform, z.w, z.h); }
      if (flight) moving = dt.el; else if (moving === dt.el) moving = null;
    }
    dt.el.classList.toggle('on', p > .8);
    if (p > .93 && !dt.landed && dt.on) { dt.landed = true; streaks(dt.el); if (FX) dt.el.classList.add('scan'); }
    if (p < .5) { dt.landed = false; dt.el.classList.remove('scan'); }
  }
  /* turn: another copy is on the stand, so this one turns in place. */
  function setDetail(dt, on, turn) {
    if (on === dt.on) return;
    if (on && !dt.el && !build(dt)) return;
    dt.on = on; dt.turn = turn;
    if (!dt.spring) return;
    if (on && turn) window.setTimeout(function () { if (dt.on) dt.spring.set(1); }, 170);   /* after the other has turned away */
    else dt.spring.set(on ? 1 : 0);
  }

  /* ---------- the line from a part to its copy (dashed) ---------- */
  var lineEls = [];
  function centre(el, st) { var r = el.getBoundingClientRect(); return [(r.left + r.right) / 2 - st.left, (r.top + r.bottom) / 2 - st.top]; }
  function drawLinks(alpha, fig) {
    var st = stage.getBoundingClientRect(), need = [];
    details.forEach(function (dt) {
      if (!dt.el || dt.p < .5 || dt.i !== fig) return;
      var src = SOURCES[dt.i]();
      if (src) need.push({ a: centre(src, st), b: centre(S.qs('.d-body', dt.el), st), cls: 'link', o: S.clamp((dt.p - .5) * 2, 0, 1) });
    });
    while (lineEls.length < need.length) { var l = document.createElementNS(NS, 'line'); links.appendChild(l); lineEls.push(l); }
    lineEls.forEach(function (l, n) {
      var q = need[n];
      if (!q) { l.style.opacity = '0'; return; }
      l.setAttribute('class', q.cls);
      l.setAttribute('x1', q.a[0].toFixed(1)); l.setAttribute('y1', q.a[1].toFixed(1));
      l.setAttribute('x2', q.b[0].toFixed(1)); l.setAttribute('y2', q.b[1].toFixed(1));
      l.style.opacity = (q.o * alpha * .55).toFixed(3);
    });
    links.style.opacity = '1';
  }

  /* ---------- what each figure does to the window when it comes into view ---------- */
  var flying = false, shownFig = -1, entered = [false, false, false, false, false];
  function autoClip() {
    if (flying) return;
    if (app.state.clips.length) { app.open('clips/' + app.state.clips[0]); return; }
    var btn = S.qs('#clipBtn'), sel = S.qs('#selection'), row = S.qs('#clipsRow');
    if (!btn || !sel || !row) return;
    flying = true;
    var from = place(sel), to = place(row), seen = 0;
    var card = document.createElement('div');
    card.className = 'fly';
    card.innerHTML = '<b>clips/2026-12-01 ….md</b>';
    card.appendChild(document.createTextNode(sel.textContent));
    window.setTimeout(function () {
      btn.classList.add('press');
      win.appendChild(card);
      new S.Spring(0, { stiffness: 46, damping: 13, precision: .004, onUpdate: function (p) {
        var q = S.clamp(p, 0, 1);
        card.style.transform = 'translate3d(' + S.lerp(from.x, to.x + 12, p).toFixed(1) + 'px,' + S.lerp(from.y, to.y - 6, p).toFixed(1) + 'px,' + (90 + Math.sin(Math.PI * q) * 260).toFixed(1) + 'px) scale(' + S.lerp(1, .46, q).toFixed(3) + ')';
        card.style.opacity = String(S.clamp((1.04 - p) * 9, 0, 1));
        if (Math.abs(p - seen) > .09 && q < .95) { seen = p; ghost(win, card.style.transform, 220, card.offsetHeight); }
        moving = q < .97 ? card : null;
      }, onRest: function () {
        moving = null;
        card.remove(); btn.classList.remove('press'); flying = false;
        app.clip(); drawUnder(); entered[1] = true;
      } }).set(1);
    }, 500);
  }
  function enter(fig) {
    if (fig === 0) { win.dataset.focus = 'social'; if (app.state.section !== 0) app.setSection(0); entered[0] = true; }
    else if (fig === 1) { win.dataset.focus = 'clip'; if (app.state.section !== 3) app.setSection(3); if (app.state.clips.length) entered[1] = true; autoClip(); }
    else if (fig === 2) {
      win.dataset.focus = 'notes';
      if (!S.qs('.pane[data-pane="notes"]', win.querySelector('.panes.on'))) app.setSection(3);
      app.open(app.state.clips.length ? 'clips/' + app.state.clips[0] : 'notes/Hooks.md');
      app.state.graph = true; app.draw(); entered[2] = true;
    } else {
      delete win.dataset.focus;
      if (fig === 3) { drawUnder(); entered[3] = true; }
      if (fig === 4) entered[4] = true;
    }
  }

  /* ---------- what can be touched: a light that walks from control to control ---------- */
  var aura = document.createElement('div');
  aura.className = 'aura';
  win.appendChild(aura);
  var AURA = ['#clipBtn', '.panes.on .tab:not(.cur)[data-act]', '.chip:not(.on)', '.panes.on .ctl[data-act="graph"]', '[data-menu="View"]', '.row[data-act]'];
  var auraAt = 0, auraOn = false;
  function auraStep() {
    for (var n = 0; n < AURA.length; n++) {
      var el = S.qs(AURA[(auraAt + n) % AURA.length], win);
      if (el && el.offsetWidth) {
        auraAt = (auraAt + n + 1) % AURA.length;
        var r = place(el);
        aura.style.width = (r.w + 10) + 'px'; aura.style.height = (r.h + 10) + 'px';
        aura.style.borderRadius = Math.min(14, (r.h + 10) / 2) + 'px';
        aura.style.transform = 'translate(' + (r.x - 5) + 'px,' + (r.y - 5) + 'px)';
        return;
      }
    }
  }
  function setAura(on) {
    if (on === auraOn) return;
    auraOn = on;
    aura.style.opacity = on ? '1' : '0';
    if (on) auraStep();
  }
  window.setInterval(function () { if (auraOn) auraStep(); }, 1900);
  win.addEventListener('click', function () { window.setTimeout(function () { if (auraOn) auraStep(); }, 60); });

  /* ---------- the board answers the hand: its squares turn over ----------
     A square of the board under the pointer turns over to an orange back and
     takes its neighbours with it; a click sends a ring of them out; now and
     then one turns by itself. Squares under the window stay put.
     Kept quiet: small squares, pale backs, a small ring.
     Tune: TILE (two cells of the grid), HOLD (how long a square stays turned). */
  var flipsEl = S.qs('#flips'), TILE = 48, HOLD = 900, MAXF = 200, flips = {}, flipPool = [], flipCount = 0;
  var hand = { x: 0, y: 0, moved: false, cell: null }, idle = 0, aliveShown = -1;
  var marks = [[0, 0], [W, 0], [W, H], [0, H]].map(function (m) {
    var el = document.createElement('i');
    el.style.cssText = 'position:absolute;left:0;top:0;width:0;height:0;pointer-events:none;transform:translate3d(' + m[0] + 'px,' + m[1] + 'px,-5px)';
    rig.appendChild(el);
    return el;
  });
  /* Where a point of the screen lies on the board, in the window's own pixels:
     through the four corners of the window as the camera shows them now. */
  function onBoard(sx0, sy0) {
    var q = marks.map(function (el) { var r = el.getBoundingClientRect(); return [r.left, r.top]; });
    var x0 = q[0][0], y0 = q[0][1], x1 = q[1][0], y1 = q[1][1], x2 = q[2][0], y2 = q[2][1], x3 = q[3][0], y3 = q[3][1];
    var dx1 = x1 - x2, dx2 = x3 - x2, sx = x0 - x1 + x2 - x3, dy1 = y1 - y2, dy2 = y3 - y2, sy = y0 - y1 + y2 - y3;
    var den = dx1 * dy2 - dx2 * dy1;
    if (Math.abs(den) < 1e-6) return null;
    var g = (sx * dy2 - dx2 * sy) / den, h = (dx1 * sy - sx * dy1) / den;
    var a = x1 - x0 + g * x1, b = x3 - x0 + h * x3, c = x0, d = y1 - y0 + g * y1, e = y3 - y0 + h * y3, f = y0;
    var G = d * h - e * g, Hh = b * g - a * h, I = a * e - b * d;
    var w = G * sx0 + Hh * sy0 + I, ref = G * (x0 + x2) / 2 + Hh * (y0 + y2) / 2 + I;
    if (Math.abs(w) < 1e-9 || w * ref <= 0) return null;       /* beyond the horizon */
    return { x: ((e - f * h) * sx0 + (c * h - b) * sy0 + (b * f - c * e)) / w * W, y: ((f * g - d) * sx0 + (a - c * g) * sy0 + (c * d - a * f)) / w * H };
  }
  function flipAt(c, r, o) {
    var x = c * TILE, y = r * TILE;
    if (x + TILE > -14 && x < W + 14 && y + TILE > -14 && y < H + 14) return;      /* under the window */
    if (Math.abs(x) > 9000 || Math.abs(y) > 9000) return;
    var key = c + ':' + r, f = flips[key], now = performance.now();
    if (f) {
      f.until = Math.max(f.until, now + o.delay + o.hold);
      if (o.hot) f.el.classList.add('hot');
      if (f.state === 2) { f.state = 1; f.el.classList.add('on'); }
      return;
    }
    if (flipCount >= MAXF) return;
    var el = flipPool.pop();
    if (!el) { el = document.createElement('div'); el.innerHTML = '<div class="ft-in"><i></i><i class="bk"></i></div>'; flipsEl.appendChild(el); }
    el.className = 'ft' + (o.axis === 'x' ? ' x' : '') + (o.dir < 0 ? ' neg' : '') + (o.hot ? ' hot' : '');
    el.style.transform = 'translate3d(' + x + 'px,' + y + 'px,-4px)';
    el.style.display = '';
    flips[key] = { el: el, at: now + o.delay, until: now + o.delay + o.hold, state: 0, gone: 0 };
    flipCount++;
  }
  function turnSquares(alive, dt) {
    if (Math.abs(alive - aliveShown) > .01) { aliveShown = alive; flipsEl.style.setProperty('--alive', alive.toFixed(2)); }
    var now = performance.now();
    for (var key in flips) {
      var f = flips[key];
      if (f.state === 0 && now >= f.at) { f.el.classList.add('on'); f.state = 1; }
      else if (f.state === 1 && now >= f.until) { f.el.classList.remove('on'); f.state = 2; f.gone = now + 700; }
      else if (f.state === 2 && now >= f.gone) { f.el.style.display = 'none'; flipPool.push(f.el); delete flips[key]; flipCount--; }
    }
    if (alive < .4) { hand.moved = false; hand.cell = null; return; }
    if (hand.moved) {
      hand.moved = false;
      var b = onBoard(hand.x, hand.y);
      if (b) {
        var c = Math.floor(b.x / TILE), r = Math.floor(b.y / TILE), was = hand.cell;
        if (!was || was[0] !== c || was[1] !== r) {
          var dc = was ? c - was[0] : 1, dr = was ? r - was[1] : 0, axis = Math.abs(dc) >= Math.abs(dr) ? 'y' : 'x', dir = (axis === 'y' ? dc : -dr) < 0 ? -1 : 1;
          hand.cell = [c, r];
          flipAt(c, r, { delay: 0, hold: HOLD, hot: true, axis: axis, dir: dir });
          [[1, 0], [-1, 0], [0, 1], [0, -1]].forEach(function (n, i) { flipAt(c + n[0], r + n[1], { delay: 80 + i * 30, hold: HOLD * .6, axis: axis, dir: dir }); });
        }
      }
    }
    /* Now and then a square somewhere on screen turns by itself. */
    idle += dt;
    if (idle > 2.6) {
      idle = 0;
      var s = onBoard(vw * (.08 + Math.random() * .84), vh * (.3 + Math.random() * .62));
      if (s) flipAt(Math.floor(s.x / TILE), Math.floor(s.y / TILE), { delay: 0, hold: 1500, axis: Math.random() < .5 ? 'x' : 'y', dir: 1 });
    }
  }
  /* A click on the board: a ring of squares goes out from it. */
  stage.addEventListener('click', function (e) {
    if (still || cam.lift < .4 || (e.target.closest && e.target.closest('.win'))) return;
    var b = onBoard(e.clientX, e.clientY);
    if (!b) return;
    var c0 = Math.floor(b.x / TILE), r0 = Math.floor(b.y / TILE);
    for (var dc = -5; dc <= 5; dc++) for (var dr = -5; dr <= 5; dr++) {
      var d = Math.sqrt(dc * dc + dr * dr);
      if (d <= 5.2) flipAt(c0 + dc, r0 + dr, { delay: d * 60, hold: 420 + (5.2 - d) * 50, hot: d < .5, axis: Math.abs(dc) >= Math.abs(dr) ? 'y' : 'x', dir: dc + dr < 0 ? -1 : 1 });
    }
  });

  /* ---------- the camera ---------- */
  var cam = key(0, -1), pointer = { x: 0, y: 0 }, clock = 0, showing = -1;
  /* The window used to open from its pieces (APART). It now arrives through the band of particles,
     already whole; `apart` stays, at 0, for whoever wants the old opening back. */
  var apart = 0;
  function target(p) {
    var a = KEYS[0], b = KEYS[KEYS.length - 1];
    for (var i = 0; i < KEYS.length - 1; i++) if (p >= KEYS[i].at && p <= KEYS[i + 1].at) { a = KEYS[i]; b = KEYS[i + 1]; break; }
    var t = S.smooth(a.at, b.at, p), out = { fig: a.fig };
    for (var n in FLAT) out[n] = S.lerp(a[n], b[n], t);
    return out;
  }
  function frame(dt) {
    clock += dt;
    var top = journey.getBoundingClientRect().top, span = journey.offsetHeight - vh;
    if (top > vh * 1.4) return;                 /* the landing is on screen, not this */
    var raw = span > 0 ? S.clamp(-top / span, 0, 1) : 0;
    /* Everything below runs on what is left of the scroll once the photograph has turned into the copy. */
    var p = S.clamp((raw - ENTRY) / (1 - ENTRY), 0, 1), goal = target(p), k = 1 - Math.exp(-dt * LAG);
    drawEntry(raw);
    if (apart > .002 && p < .02) { var a = S.clamp(apart, 0, 1.2); for (var m in FLAT) goal[m] = S.lerp(goal[m], APART[m], a); k = 1; }
    for (var n in FLAT) cam[n] += (goal[n] - cam[n]) * k;
    /* The zoom-through: into the chip, kept under the same point of the screen as it grows. */
    var zz = S.smooth(CLOSE, CLOSE + .045, p);
    if (zz > 0) {
      var chip = S.qs('.chip.on', win), c = chip ? place(chip) : { x: 10, y: 41, w: 70, h: 26 };
      var qx = c.x + c.w - 9, qy = c.y + c.h / 2;
      cam.px = qx; cam.py = qy;
      cam.tx = S.lerp(FLAT.tx + (qx - FLAT.px) * fit / vw, .5, zz);
      cam.ty = S.lerp(FLAT.ty + (qy - FLAT.py) * fit / vh, .5, zz);
      cam.s = Math.exp(zz * Math.log(ZOOM));
      cam.rx = cam.rz = cam.lift = 0;
    }
    if (goal.fig !== shownFig) { shownFig = goal.fig; if (shownFig >= 0) enter(shownFig); else if (p < SPAN[0][0] || p > LAND) delete win.dataset.focus; }

    unfold(goal.lift);
    /* One copy at a time: the one of the latest figure the scroll has reached. */
    var want = -1;
    if (p < LAND) SPAN.forEach(function (sp, i) { if (p >= sp[0] + .012 && entered[i]) want = i; });
    if (want !== showing) {
      var turn = want >= 0 && showing >= 0;
      details.forEach(function (d) { setDetail(d, d.i === want, turn); });
      showing = want;
    }

    /* The camera never quite stops: a slow drift, and a little give to the pointer. */
    var alive = S.clamp(cam.lift, 0, 1);
    var rz = cam.rz + alive * (Math.sin(clock * .33) * 1.3 + pointer.x * 2.6);
    var rx = cam.rx + alive * (Math.cos(clock * .27) * .7 - pointer.y * 1.6);
    rig.style.transformOrigin = cam.px.toFixed(1) + 'px ' + cam.py.toFixed(1) + 'px';
    rig.style.transform = 'translate3d(' + (cam.tx * vw - cam.px).toFixed(1) + 'px,' + (cam.ty * vh - cam.py).toFixed(1) + 'px,0) rotateX(' + rx.toFixed(3) + 'deg) rotateZ(' + rz.toFixed(3) + 'deg) scale(' + (fit * cam.s).toFixed(4) + ')';
    stage.style.perspective = cam.persp.toFixed(0) + 'px';
    board.style.opacity = glow.style.opacity = veil.style.opacity = alive.toFixed(3);
    turnSquares(alive, dt);
    var flat = 1 - S.smooth(0, .5, cam.lift), early = p < .5;
    descriptor.style.opacity = early ? flat.toFixed(3) : '0';
    cue.style.opacity = early ? flat.toFixed(3) : '0';
    closing.style.opacity = '0';
    /* The problem, said once, while the window comes apart (before the first step). */
    problem.style.opacity = (S.smooth(.035, .06, p) * (1 - S.smooth(.095, .115, p))).toFixed(3);
    setAura(cam.lift < .03 && goal.lift < .03 && p < CLOSE);

    drawEnd(S.smooth(CLOSE + .045, .995, p), S.smooth(CLOSE, CLOSE + .045, p));

    /* The plate speaks from the copy once it has landed; until then, from the part. */
    var fig = goal.fig, span = fig >= 0 ? SPAN[fig] : null, share = span ? (p - span[0]) / (span[1] - span[0]) : 0;
    var vis = fig >= 0 ? S.smooth(.04, .16, share) * (1 - S.smooth(.88, 1, share)) : 0;
    caption.style.opacity = leader.style.opacity = vis.toFixed(3);
    drawLinks(alive, goal.fig);
    track(moving && moving.isConnected ? moving : null);
    if (fig >= 0) {
      setCaption(fig);
      var cx = SLOT.x * vw, cy = SLOT.y * vh;
      caption.style.transform = 'translate(' + cx.toFixed(1) + 'px,' + (cy + (1 - vis) * 10).toFixed(1) + 'px)';
      var dt2 = details[fig], part = dt2.el && dt2.p > .6 ? S.qs('.d-body', dt2.el) : SOURCES[fig]();
      if (part) {
        var r = part.getBoundingClientRect(), st = stage.getBoundingClientRect();
        var fromX = cx + 320, fromY = cy + 26;
        var ax = S.lerp((r.left + r.right) / 2 - st.left, S.clamp(fromX, r.left - st.left, r.right - st.left), .55);
        var ay = S.lerp((r.top + r.bottom) / 2 - st.top, S.clamp(fromY, r.top - st.top, r.bottom - st.top), .55);
        line.setAttribute('x1', fromX.toFixed(1)); line.setAttribute('y1', fromY.toFixed(1));
        line.setAttribute('x2', ax.toFixed(1)); line.setAttribute('y2', ay.toFixed(1));
        end.setAttribute('x', (ax - 3).toFixed(1)); end.setAttribute('y', (ay - 3).toFixed(1));
      }
    }
  }

  function drawWords() {
    var host = S.qs('#eBig'), end = S.t('end') || {};
    host.innerHTML = '';
    words = (end.words || []).map(function (text, i) {
      var w = document.createElement('span');
      w.className = 'e-word' + (i % 2 ? ' line' : '');
      w.textContent = text;
      host.appendChild(w);
      return w;
    });
    slots = end.slots || [];
    S.qs('#ePrint').textContent = (S.brand.name + '  ·  ' + S.brand.version + '  ·  2026-12  ·  PROOF').toUpperCase();
    swap();
  }
  /* The lockup's one slot: what stands after the fixed words is swapped, the rest never moves. */
  var slots = [], slotAt = 0, locked = false;
  function swap() {
    var el = S.qs('#eSlot');
    if (!slots.length) return;
    el.classList.remove('in');
    void el.offsetWidth;
    el.textContent = slots[slotAt % slots.length];
    el.classList.add('in');
  }
  window.setInterval(function () { if (locked) { slotAt += 1; swap(); } }, 1250);
  function back(t) { var c = 1.9; return 1 + (c + 1) * Math.pow(t - 1, 3) + c * Math.pow(t - 1, 2); }   /* lands a little past, then settles */
  /* e: 0 to 1 over the closing card. flood: 0 to 1 while the camera goes into the orange. */
  var TOPS = [.02, .34, .1, .4], TILT = [-3, 2, 0, -2];
  function drawEnd(e, flood) {
    endcard.style.opacity = S.smooth(.5, .92, flood).toFixed(3);
    endcard.style.visibility = flood > .01 ? 'visible' : 'hidden';
    /* Words far too large for the screen cross it, one after another, in turn from each side. */
    words.forEach(function (w, i) {
      var t = (e - (.02 + i * .125)) / .2, wide = w.offsetWidth;
      var x = i % 2 ? S.lerp(-wide - 40, vw + 20, t) : S.lerp(vw + 20, -wide - 40, t);
      w.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + (TOPS[i % 4] * vh).toFixed(1) + 'px,0) rotate(' + TILT[i % 4] + 'deg)';
      w.style.opacity = t > 0 && t < 1 ? '1' : '0';
    });
    /* The cube drops, lands (a ring goes out from under it), opens like a box, and the name comes out. */
    var drop = S.smooth(.56, .65, e), open = S.smooth(.67, .8, e), out = S.smooth(.79, .9, e);
    var box = S.qs('#eBox'), ring = S.qs('#eRing'), lock = S.qs('#eLock');
    box.style.setProperty('--open', open.toFixed(3));
    box.style.setProperty('--drop', ((1 - back(drop)) * 1300).toFixed(1) + 'px');
    box.style.opacity = (S.smooth(.555, .58, e) * (1 - S.smooth(.8, .87, e))).toFixed(3);
    var r = S.smooth(.645, .74, e);
    ring.style.transform = 'rotateX(58deg) scale(' + (r * 9).toFixed(3) + ')';
    ring.style.opacity = (r > 0 && r < 1 ? 1 - r : 0).toFixed(3);
    lock.style.opacity = out.toFixed(3);
    lock.style.transform = 'scale(' + S.lerp(.16, 1, back(out)).toFixed(4) + ')';
    endcard.classList.toggle('proof', e > .88);
    locked = e > .9;
  }
  S.onLang(function () { shown = -2; drawPlates(); drawUnder(); drawWords(); });
  window.addEventListener('resize', function () {
    var was = still;
    still = S.reduced || window.innerWidth < 900;
    if (was !== still) { window.location.reload(); return; }
    measure();
  });
  window.addEventListener('pointermove', function (e) {
    pointer.x = (e.clientX / Math.max(1, vw) - .5) * 2;
    pointer.y = (e.clientY / Math.max(1, vh) - .5) * 2;
    hand.x = e.clientX; hand.y = e.clientY; hand.moved = true;
  }, { passive: true });

  S.applyLang();
  drawPlates();
  drawUnder();
  drawWords();
  measure();
  if (still) setAura(true); else S.ticker.add(frame);
})();
