/* journey.js: the scroll drives a camera. The window starts flat and usable;
   it leans back onto a board and unfolds into its layers; then, one part at
   a time, a copy of the part is pulled out and set beside the window, and
   the caption speaks from that copy. The copies stand in a row, tied to one
   another, and the camera travels sideways along them; at the end it steps
   back to see the whole row, and everything folds into the flat window.
   Tune: DETAILS (where each copy stands), SHOTS (how the camera frames it),
   STAGGER and HINGE (the unfolding), LAG (how the camera follows). */
(function () {
  'use strict';
  var S = window.Site, app = S.app;
  var journey = S.qs('#journey'), stage = S.qs('#stage'), rig = S.qs('#rig'), win = S.qs('#win');
  if (!journey || !app) return;
  var board = S.qs('#board'), glow = S.qs('#glow'), veil = S.qs('#veil'), under = S.qs('#under'), links = S.qs('#links');
  var caption = S.qs('#caption'), leader = S.qs('#leader'), line = S.qs('#leaderLine'), end = S.qs('#leaderEnd');
  var descriptor = S.qs('#descriptor'), closing = S.qs('#closing'), cue = S.qs('#cue');
  var W = 1440, H = 900, NS = 'http://www.w3.org/2000/svg';

  var still = S.reduced || window.innerWidth < 900;
  document.documentElement.classList.toggle('still', still);

  /* Experimental effects, on trial. Add ?fx=0 to the address to see the page without them.
     12 heat afterimage: what moved leaves a pink trail with a blue bleed.
     13 time streaks: vertical lines of light where a copy lands.
     14 flowing stripes: pale blue stripes run through a copy as it lands, and
        a red ellipse follows whatever is moving. */
  var FX = !/[?&]fx=0/.test(window.location.search) && !S.reduced;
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

  /* ---------- where the copies stand: a row to the right of the window ---------- */
  var DETAILS = [
    { x: 1640, y: 56, z: 150, scale: 1 },       /* the SNS Columns pane */
    { x: 2480, y: 210, z: 220, scale: 1 },      /* the clip, as the file it became */
    { x: 3200, y: 40, z: 160, scale: 1.25 },    /* the Notes pane with the graph */
    { x: 3880, y: 170, z: 110, scale: .62 },    /* the folder */
    { x: 4900, y: 90, z: 60, scale: .8 }        /* the window in the other theme */
  ];
  /* The camera for each figure: it comes in at `a` and leaves at `b`, moving
     sideways in between. dx: how far it travels past the copy's centre. */
  /* No two figures share an angle. persp is the lens: a small number is a
     wide lens held close (strong perspective, like leaning into a screen),
     a large one is a long lens from far away (flat, like a drawing).
     rx: how far the camera leans back (75 looks across the board, 35 looks
     down on it). rz: which side it stands on. */
  var SHOTS = [
    { rx: 66, rx2: 53, rz: -27, rz2: -9, dx: 170, fill: .5, persp: 1300 },    /* low and close, sweeping past */
    { rx: 52, rx2: 58, rz: 20, rz2: 7, dx: 130, fill: .44, persp: 1900 },     /* from the other side */
    { rx: 36, rx2: 54, rz: -34, rz2: -20, dx: 150, fill: .44, persp: 2600 },  /* from above, then leaning in */
    { rx: 72, rx2: 56, rz: -22, rz2: -6, dx: 190, fill: .56, persp: 1300 },   /* along the board, very close */
    { rx: 57, rx2: 60, rz: 16, rz2: -14, dx: 220, fill: .6, persp: 1700 }     /* a slow turn around the pair */
  ];
  var SPAN = [[.19, .30], [.35, .46], [.51, .61], [.66, .76], [.80, .895]];   /* each figure's share of the scroll */
  var LAND = .955;        /* from here everything folds back into the flat window */
  var LAG = 6.5;          /* how quickly the camera catches the scroll (1/s) */
  var RISE = 520;         /* px the window lifts to show the folder under it */
  var STAGGER = .075;     /* each layer starts to lift this much later than the one before */
  var HINGE = 15;         /* degrees a pane swings while it unfolds */
  var SLOT = { x: .05, y: .6 };   /* where the caption plate sits, as shares of the viewport */

  var FLAT = { rx: 0, rz: 0, s: 1, px: 720, py: 450, tx: .5, ty: .478, lift: 0, rise: 0, persp: 4200 };
  function key(at, fig, o) { var k = { at: at, fig: fig }; for (var n in FLAT) k[n] = o && o[n] != null ? o[n] : FLAT[n]; return k; }
  function size(i) {      /* the size a copy has where it stands */
    var base = [[706, 788], [600, 430], [422, 788], [1440, 900], [1440, 900]][i];
    return { w: base[0] * DETAILS[i].scale, h: base[1] * DETAILS[i].scale };
  }
  function shot(i, late) {
    var d = DETAILS[i], z = size(i), sh = SHOTS[i];
    return { rx: late ? sh.rx2 : sh.rx, rz: late ? sh.rz2 : sh.rz, s: S.clamp(sh.fill * W / z.w, .42, 1.15), px: d.x + z.w / 2 + (late ? sh.dx : -sh.dx), py: d.y + z.h / 2, tx: .6, ty: .5, lift: 1, persp: sh.persp };
  }
  var OVER = { rx: 58, rz: -26, s: .9, tx: .5, ty: .52, lift: 1, persp: 1700 };
  var UNDER = { rx: 64, rz: -30, s: .6, px: 720, py: 450, tx: .5, ty: .72, lift: 1, rise: 1, persp: 1500 };
  var ROW = { rx: 62, rz: -18, s: .22, px: 2850, py: 450, tx: .5, ty: .52, lift: 1, persp: 1500 };
  var KEYS = [key(0, -1), key(.04, -1), key(.125, -1, OVER)];
  SPAN.forEach(function (sp, i) {
    if (i === 3) {      /* the folder: first under the lifted window, then its copy in the row */
      KEYS.push(key(sp[0], 3, UNDER), key(sp[0] + .035, 3, UNDER));
      var late = shot(3, true); late.rise = 1;
      KEYS.push(key(sp[1] - .02, 3, late), key(sp[1], -1, late));
    } else KEYS.push(key(sp[0], i, shot(i, false)), key(sp[1], -1, shot(i, true)));
  });
  KEYS.push(key(.93, -1, ROW), key(LAND, -1, ROW), key(.992, -1), key(1, -1));

  var vw = 0, vh = 0, fit = 1;
  function measure() {
    vw = stage.clientWidth; vh = window.innerHeight;
    fit = still ? (vw - 24) / W : Math.min((vw - 56) / W, (vh - 76) / H);
    if (still) {
      stage.style.height = Math.ceil(H * fit + 24) + 'px';
      rig.style.transformOrigin = '0 0';
      rig.style.transform = 'translate(12px, 12px) scale(' + fit.toFixed(4) + ')';
    }
  }
  function place(el) {          /* an element's place in the window's own plane, before any lean */
    var x = 0, y = 0, w = el.offsetWidth, h = el.offsetHeight;
    while (el && el !== win && el !== rig) { x += el.offsetLeft; y += el.offsetTop; el = el.offsetParent; }
    return { x: x, y: y, w: w, h: h };
  }

  /* ---------- captions ---------- */
  function figures() { return S.t('figures') || []; }
  function num(i) { return 'FIG. ' + (i + 1); }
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
        if (pane) host.style.setProperty('--hinge', (Math.sin(Math.PI * S.clamp(v, 0, 1)) * HINGE * dir).toFixed(2));
      } })
    };
  });
  function unfold(lift) {
    layers.forEach(function (l) {
      var want = S.smooth(l.from, l.to, lift);
      if (Math.abs(want - l.spring.target) > .004) l.spring.set(want);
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
    function () { return under; },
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
  /* A copy leaves its part, arcs over the board and lands in its place. */
  function pose(dt) {
    if (!dt.el) return;
    var d = DETAILS[dt.i], z = size(dt.i), f = dt.from, p = dt.p, q = S.clamp(p, 0, 1);
    var k = S.lerp(Math.min(f.w / z.w, f.h / z.h, 1), 1, p);
    var x = S.lerp(f.x, d.x, p), y = S.lerp(f.y, d.y, p), zz = S.lerp(70, d.z, p) + Math.sin(Math.PI * q) * 240;
    dt.el.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + y.toFixed(1) + 'px,' + zz.toFixed(1) + 'px) rotateZ(' + ((1 - p) * -7).toFixed(2) + 'deg) scale(' + k.toFixed(4) + ')';
    dt.el.style.opacity = S.clamp(p * 5, 0, 1).toFixed(3);
    dt.shadow.style.transform = 'translate3d(' + (x + 26).toFixed(1) + 'px,' + (y + 44).toFixed(1) + 'px,-3px) scale(' + k.toFixed(4) + ')';
    dt.shadow.style.opacity = (S.clamp(p, 0, 1) * (1 - Math.sin(Math.PI * q) * .55)).toFixed(3);
    dt.el.classList.toggle('on', p > .8);
    /* In flight: a trail behind it, and the ellipse on it. Landing: streaks and stripes. */
    var flight = dt.spring && dt.spring.active && q > .04 && q < .93;
    if (flight && Math.abs(p - (dt.ghostAt || 0)) > .075) { dt.ghostAt = p; ghost(rig, dt.el.style.transform, z.w, z.h); }
    if (flight) moving = dt.el; else if (moving === dt.el) moving = null;
    if (p > .93 && !dt.landed && dt.on) { dt.landed = true; streaks(dt.el); dt.el.classList.add('scan'); }
    if (p < .5) { dt.landed = false; dt.el.classList.remove('scan'); }
  }
  function setDetail(dt, on) {
    if (on === dt.on) return;
    if (on && !dt.el && !build(dt)) return;
    dt.on = on;
    if (dt.spring) dt.spring.set(on ? 1 : 0);
  }

  /* ---------- the lines: part to copy (dashed), copy to copy (the row) ---------- */
  var lineEls = [];
  function centre(el, st) { var r = el.getBoundingClientRect(); return [(r.left + r.right) / 2 - st.left, (r.top + r.bottom) / 2 - st.top]; }
  /* The track on the board: from the window to the first copy, then copy to
     copy. Each piece draws itself toward the next copy as that copy lands. */
  var rails = DETAILS.map(function (d, i) {
    var a = i ? [DETAILS[i - 1].x + size(i - 1).w / 2, DETAILS[i - 1].y + size(i - 1).h / 2] : [W - 40, H / 2];
    var z = size(i), b = [d.x + z.w / 2, d.y + z.h / 2];
    var el = document.createElement('div');
    el.className = 'rail';
    el.style.width = Math.hypot(b[0] - a[0], b[1] - a[1]).toFixed(1) + 'px';
    el.dataset.at = 'translate3d(' + a[0].toFixed(1) + 'px,' + a[1].toFixed(1) + 'px,-3px) rotate(' + (Math.atan2(b[1] - a[1], b[0] - a[0]) * 180 / Math.PI).toFixed(2) + 'deg)';
    rig.insertBefore(el, win);
    return el;
  });
  function drawLinks(alpha, fig) {
    var st = stage.getBoundingClientRect(), need = [];
    details.forEach(function (dt) {
      var p = dt.el ? S.clamp(dt.p, 0, 1) : 0;
      rails[dt.i].style.transform = rails[dt.i].dataset.at + ' scaleX(' + p.toFixed(3) + ')';
      rails[dt.i].style.opacity = (p * alpha).toFixed(3);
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

  /* ---------- the camera ---------- */
  var cam = key(0, -1), pointer = { x: 0, y: 0 }, clock = 0;
  function target(p) {
    var a = KEYS[0], b = KEYS[KEYS.length - 1];
    for (var i = 0; i < KEYS.length - 1; i++) if (p >= KEYS[i].at && p <= KEYS[i + 1].at) { a = KEYS[i]; b = KEYS[i + 1]; break; }
    var t = S.smooth(a.at, b.at, p), out = { fig: a.fig };
    for (var n in FLAT) out[n] = S.lerp(a[n], b[n], t);
    return out;
  }
  function progress() {
    var top = journey.getBoundingClientRect().top, span = journey.offsetHeight - vh;
    return span > 0 ? S.clamp(-top / span, 0, 1) : 0;
  }
  function frame(dt) {
    clock += dt;
    var p = progress(), goal = target(p), k = 1 - Math.exp(-dt * LAG);
    for (var n in FLAT) cam[n] += (goal[n] - cam[n]) * k;
    if (goal.fig !== shownFig) { shownFig = goal.fig; if (shownFig >= 0) enter(shownFig); else if (p < SPAN[0][0] || p > LAND) delete win.dataset.focus; }

    unfold(goal.lift);
    details.forEach(function (d) { setDetail(d, entered[d.i] && p >= SPAN[d.i][0] + (d.i === 3 ? .045 : .012) && p < LAND); });

    /* The camera never quite stops: a slow drift, and a little give to the pointer. */
    var alive = S.clamp(cam.lift, 0, 1);
    var rz = cam.rz + alive * (Math.sin(clock * .33) * 1.3 + pointer.x * 2.6);
    var rx = cam.rx + alive * (Math.cos(clock * .27) * .7 - pointer.y * 1.6);
    rig.style.transformOrigin = cam.px.toFixed(1) + 'px ' + cam.py.toFixed(1) + 'px';
    rig.style.transform = 'translate3d(' + (cam.tx * vw - cam.px).toFixed(1) + 'px,' + (cam.ty * vh - cam.py).toFixed(1) + 'px,0) rotateX(' + rx.toFixed(3) + 'deg) rotateZ(' + rz.toFixed(3) + 'deg) scale(' + (fit * cam.s).toFixed(4) + ')';
    stage.style.perspective = cam.persp.toFixed(0) + 'px';
    win.style.transform = cam.rise > .002 ? 'translateZ(' + (cam.rise * RISE).toFixed(1) + 'px)' : '';
    board.style.opacity = glow.style.opacity = veil.style.opacity = alive.toFixed(3);
    under.style.opacity = S.clamp(cam.rise * 1.6, 0, 1).toFixed(3);
    var flat = 1 - S.smooth(0, .5, cam.lift);
    descriptor.style.opacity = p > .97 ? '0' : flat.toFixed(3);
    cue.style.opacity = p > .97 ? '0' : flat.toFixed(3);
    closing.style.opacity = p > .97 ? flat.toFixed(3) : '0';
    setAura(cam.lift < .03 && goal.lift < .03);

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

  S.onLang(function () { shown = -2; drawPlates(); drawUnder(); });
  window.addEventListener('resize', function () {
    var was = still;
    still = S.reduced || window.innerWidth < 900;
    if (was !== still) { window.location.reload(); return; }
    measure();
  });
  window.addEventListener('pointermove', function (e) {
    pointer.x = (e.clientX / Math.max(1, vw) - .5) * 2;
    pointer.y = (e.clientY / Math.max(1, vh) - .5) * 2;
  }, { passive: true });

  S.applyLang();
  drawPlates();
  drawUnder();
  measure();
  if (still) setAura(true); else S.ticker.add(frame);
})();
