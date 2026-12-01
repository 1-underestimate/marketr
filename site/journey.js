/* journey.js: the scroll drives a camera. The window starts flat and usable,
   leans back onto a board and comes apart into its layers, shows one part at
   a time with a caption tied to it, then comes together again.
   Tune KEYS (where the camera is at each share of the scroll) and LAG. */
(function () {
  'use strict';
  var S = window.Site, app = S.app;
  var journey = S.qs('#journey'), stage = S.qs('#stage'), rig = S.qs('#rig'), win = S.qs('#win');
  if (!journey || !app) return;
  var board = S.qs('#board'), under = S.qs('#under');
  var caption = S.qs('#caption'), leader = S.qs('#leader'), line = S.qs('#leaderLine'), end = S.qs('#leaderEnd');
  var descriptor = S.qs('#descriptor'), closing = S.qs('#closing'), cue = S.qs('#cue');
  var W = 1440, H = 900;

  /* at: share of the scroll. rx, rz: the lean (degrees). s: size against the
     fitted window. px, py: the point of the window the camera looks at.
     tx, ty: where that point sits on screen (shares of the viewport).
     lift: how far the layers are apart. rise: the whole window off the board.
     fig: the figure whose caption shows from this key to the next. */
  var FLAT = { rx: 0, rz: 0, s: 1, px: 720, py: 450, tx: .5, ty: .478, lift: 0, rise: 0 };
  function key(at, fig, o) { var k = { at: at, fig: fig }; for (var n in FLAT) k[n] = o && o[n] != null ? o[n] : FLAT[n]; return k; }
  var OVER = { rx: 55, rz: -24, s: .9, tx: .5, ty: .5, lift: 1 };
  var COLS = { rx: 52, rz: -18, s: .98, px: 560, py: 470, tx: .36, ty: .55, lift: 1 };
  var CLIP = { rx: 50, rz: -14, s: .98, px: 470, py: 380, tx: .36, ty: .56, lift: 1 };
  var NOTE = { rx: 52, rz: -30, s: 1.0, px: 1150, py: 430, tx: .64, ty: .55, lift: 1 };
  var FILE = { rx: 60, rz: -30, s: .62, px: 720, py: 450, tx: .54, ty: .71, lift: 1, rise: 1 };
  var THEME = { rx: 55, rz: -20, s: .86, tx: .44, ty: .54, lift: 1 };
  var THEME2 = { rx: 55, rz: -34, s: .86, tx: .44, ty: .54, lift: 1 };
  var KEYS = [
    key(0, -1), key(.045, -1),
    key(.13, -1, OVER),
    key(.19, 0, COLS), key(.30, -1, COLS),
    key(.36, 1, CLIP), key(.48, -1, CLIP),
    key(.54, 2, NOTE), key(.65, -1, NOTE),
    key(.71, 3, FILE), key(.80, -1, FILE),
    key(.85, 4, THEME), key(.93, -1, THEME2),
    key(.985, -1), key(1, -1)
  ];
  var LAG = 7;            /* how quickly the camera catches the scroll (1/s) */
  var RISE = 520;         /* px the window lifts to show the folder under it */
  var SLOTS = [           /* where each caption sits, as shares of the viewport */
    { x: .7, y: .14, part: 'social' }, { x: .7, y: .14, part: 'clip' }, { x: .06, y: .14, part: 'notes' },
    { x: .05, y: .46, part: 'under' }, { x: .72, y: .12, part: 'win' }
  ];

  var still = S.reduced || window.innerWidth < 900;
  document.documentElement.classList.toggle('still', still);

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

  /* ---------- the figures' captions ---------- */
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
    if (i === shown) return;
    shown = i;
    if (i < 0) return;
    var f = figures()[i] || {};
    S.qs('#capNum').textContent = num(i);
    S.qs('#capTitle').textContent = f.title || '';
    S.qs('#capBody').textContent = f.body || '';
  }
  function drawUnder() {
    var st = app.state, rows = [['dir', 'clips/']];
    st.clips.forEach(function (n) { rows.push(['new', n]); });
    rows.push(['dir', 'notes/'], ['', 'Hooks.md'], ['', 'Formats.md'], ['', 'Timing.md'], ['', 'Launch plan.md'], ['dir', 'assets/'], ['dir', 'inbox/'], ['dir', 'posts/'], ['', 'README.md']);
    under.innerHTML = '<h4></h4><ul>' + rows.map(function (r) {
      return '<li class="' + r[0] + '">' + S.icon(r[0] === 'dir' ? 'folder' : 'file') + '<span></span></li>';
    }).join('') + '</ul>';
    S.qs('h4', under).textContent = S.brand.workspace + '/';
    S.qsa('li span', under).forEach(function (el, i) { el.textContent = rows[i][1]; });
  }

  /* ---------- what each figure does to the window when it comes into view ---------- */
  var flying = false, themeWas = null;
  function place(el) {          /* an element's place inside the window, before any lean */
    var x = 0, y = 0, w = el.offsetWidth, h = el.offsetHeight;
    while (el && el !== win) { x += el.offsetLeft; y += el.offsetTop; el = el.offsetParent; }
    return { x: x, y: y, w: w, h: h };
  }
  function autoClip() {
    if (flying || app.state.clips.length) { if (app.state.clips.length) app.open('clips/' + app.state.clips[0]); return; }
    var btn = S.qs('#clipBtn'), sel = S.qs('#selection'), row = S.qs('#clipsRow');
    if (!btn || !sel || !row) return;
    flying = true;
    var from = place(sel), to = place(row);
    var card = document.createElement('div');
    card.className = 'fly';
    card.innerHTML = '<b>clips/2026-12-01 ….md</b>';
    card.appendChild(document.createTextNode(sel.textContent));
    window.setTimeout(function () {
      if (shownFig !== 1) { flying = false; return; }
      btn.classList.add('press');
      win.appendChild(card);
      var sp = new S.Spring(0, { stiffness: 46, damping: 13, precision: .004, onUpdate: function (p) {
        var q = S.clamp(p, 0, 1.06);
        var x = S.lerp(from.x, to.x + 12, q), y = S.lerp(from.y, to.y - 6, q);
        var z = 90 + Math.sin(Math.PI * S.clamp(q, 0, 1)) * 260;
        card.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + y.toFixed(1) + 'px,' + z.toFixed(1) + 'px) scale(' + S.lerp(1, .46, S.clamp(q, 0, 1)).toFixed(3) + ')';
        card.style.opacity = String(S.clamp((1.04 - q) * 9, 0, 1));
      }, onRest: function () {
        card.remove(); btn.classList.remove('press'); flying = false;
        app.clip(); drawUnder();
      } });
      sp.set(1);
    }, 650);
  }
  var shownFig = -1;
  function enter(fig) {
    if (fig === 0) { win.dataset.focus = 'social'; if (app.state.section !== 0) app.setSection(0); }
    else if (fig === 1) { win.dataset.focus = 'clip'; if (app.state.section !== 3) app.setSection(3); autoClip(); }
    else if (fig === 2) {
      win.dataset.focus = 'notes';
      if (!S.qs('.pane[data-pane="notes"]', win.querySelector('.panes.on'))) app.setSection(3);
      app.open(app.state.clips.length ? 'clips/' + app.state.clips[0] : 'notes/Hooks.md');
    } else { delete win.dataset.focus; }
    if (fig === 3) drawUnder();
  }
  /* Inside a figure: the second half of "notes" turns to the graph, and the
     middle of "themes" shows the other theme, then gives the visitor's back. */
  function within(fig, share) {
    if (fig === 2) {
      var want = share > .55;
      if (app.state.graph !== want) { app.state.graph = want; app.state.focus = 'notes'; app.draw(); }
    }
    if (fig === 4) {
      var other = share > .3 && share < .82;
      if (other && themeWas === null) { themeWas = S.theme(); S.setTheme(themeWas === 'dark' ? 'light' : 'dark', false); }
      if (!other && themeWas !== null) { S.setTheme(themeWas, false); themeWas = null; }
    } else if (themeWas !== null) { S.setTheme(themeWas, false); themeWas = null; }
  }

  /* ---------- the camera ---------- */
  var cam = key(0, -1), pointer = { x: 0, y: 0 }, clock = 0, lastLift = -1;
  function target(p) {
    var a = KEYS[0], b = KEYS[KEYS.length - 1], i;
    for (i = 0; i < KEYS.length - 1; i++) if (p >= KEYS[i].at && p <= KEYS[i + 1].at) { a = KEYS[i]; b = KEYS[i + 1]; break; }
    var t = S.smooth(a.at, b.at, p), out = { fig: a.fig, share: b.at > a.at ? (p - a.at) / (b.at - a.at) : 0 };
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

    if (goal.fig !== shownFig) { shownFig = goal.fig; enter(shownFig); }
    within(goal.fig, goal.share);

    /* The camera never quite stops: a slow drift, and a little give to the pointer. */
    var alive = S.clamp(cam.lift, 0, 1);
    var rz = cam.rz + alive * (Math.sin(clock * .35) * 1.1 + pointer.x * 2.4);
    var rx = cam.rx + alive * (Math.cos(clock * .28) * .6 - pointer.y * 1.6);
    var s = fit * cam.s;
    rig.style.transformOrigin = cam.px.toFixed(1) + 'px ' + cam.py.toFixed(1) + 'px';
    rig.style.transform = 'translate3d(' + (cam.tx * vw - cam.px).toFixed(1) + 'px,' + (cam.ty * vh - cam.py).toFixed(1) + 'px,0) rotateX(' + rx.toFixed(3) + 'deg) rotateZ(' + rz.toFixed(3) + 'deg) scale(' + s.toFixed(4) + ')';
    if (Math.abs(cam.lift - lastLift) > .002) { lastLift = cam.lift; win.style.setProperty('--lift', cam.lift.toFixed(3)); }
    win.style.transform = cam.rise > .002 ? 'translateZ(' + (cam.rise * RISE).toFixed(1) + 'px)' : '';
    board.style.opacity = alive.toFixed(3);
    under.style.opacity = S.clamp(cam.rise * 1.6, 0, 1).toFixed(3);
    descriptor.style.opacity = cue.style.opacity = (1 - S.smooth(0, .5, cam.lift)).toFixed(3);
    closing.style.opacity = p > .975 ? (1 - S.smooth(0, .4, cam.lift)).toFixed(3) : '0';
    if (p > .975) descriptor.style.opacity = cue.style.opacity = '0';

    /* The caption: in its slot, tied by a line to the part it speaks of. */
    var fig = goal.fig, vis = fig >= 0 ? S.smooth(0, .12, goal.share) * (1 - S.smooth(.88, 1, goal.share)) : 0;
    caption.style.opacity = leader.style.opacity = vis.toFixed(3);
    if (fig >= 0) {
      setCaption(fig);
      var slot = SLOTS[fig], cx = slot.x * vw, cy = slot.y * vh;
      caption.style.transform = 'translate(' + cx.toFixed(1) + 'px,' + (cy + (1 - vis) * 10).toFixed(1) + 'px)';
      var part = slot.part === 'under' ? under : slot.part === 'win' ? win.querySelector('.base')
        : slot.part === 'clip' ? (S.qs('#clipsRow') || S.qs('#tree')) : app.pane(slot.part);
      if (part) {
        var r = part.getBoundingClientRect(), st = stage.getBoundingClientRect();
        var fromX = cx + 160 < (r.left + r.right) / 2 ? cx + 320 : cx, fromY = cy + 26;
        var mx = (r.left + r.right) / 2 - st.left, my = (r.top + r.bottom) / 2 - st.top;
        var ax = S.lerp(mx, S.clamp(fromX, r.left - st.left, r.right - st.left), .5);
        var ay = S.lerp(my, S.clamp(fromY, r.top - st.top, r.bottom - st.top), .5);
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
  if (!still) S.ticker.add(frame);
})();
