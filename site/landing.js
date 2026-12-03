/* landing.js: what comes before the walk-through, made of photographs of the
   app (window.SHOTS, written by tools/shots.ps1).

   One card stays on screen while the scroll works on it:
     1. It starts tilted back under the heading and appears as a dot matrix;
        the scroll lays it flat (the scroll card: 20 degrees to none, 1.05 to 1).
        Under the pointer the photograph is a dot matrix again.
     2. It turns into the next photograph, three times, as particles.
     3. It is cut along a grid, and every cell turns over to show one part of
        the app, with what that part is called.
   Then a wall of all the photographs, drifting; a tile comes forward under
   the pointer.
   Tune: FLAT, REST, MORPH, CRACK, FLIP, HOLD (the scroll each step takes, in
   screen heights x 100), CELLS (the cut), ANCHOR (where a plate's line ends). */
(function () {
  'use strict';
  var S = window.Site, SH = window.SHOTS;
  var scene = S.qs('#shotScene');
  if (!scene || !SH) return;
  var pin = S.qs('#shotPin'), head = S.qs('#heroHead'), card = S.qs('#heroCard'), frameEl = S.qs('#heroFrame'), screen = S.qs('#heroScreen');
  var fx = S.qs('#heroFx'), cellsEl = S.qs('#cells'), slot = S.qs('#plateSlot'), lineSvg = S.qs('#plateLine'), cue = S.qs('#heroCue');
  var still = S.reduced || window.innerWidth < 900;
  var PW = SH.size[0], PH = SH.size[1], RATIO = PW / PH;
  function url(key) { return SH.dir + key + '.png'; }

  /* The photographs the card goes through, and where each plate's line ends (in the photograph's own pixels). */
  var SEQ = ['story', 'graph', 'clips', 'story-dark'];
  var ANCHOR = [[300, 616], [1033, 629], [880, 610], null];
  /* The cut: a cell's place on a grid of 12 x 8, and the part its back shows (a photograph and a rectangle of it). */
  var CELLS = [
    { g: [0, 0, 5, 3], shot: 'story', crop: [320, 222, 510, 287], label: 'boards/storyboard.json' },
    { g: [5, 0, 4, 3], shot: 'palette', crop: [441, 84, 558, 392], label: 'Ctrl+Shift+P' },
    { g: [9, 0, 3, 6], shot: 'story', crop: [6, 80, 290, 546], label: 'Sample-project/' },
    { g: [0, 3, 4, 5], shot: 'graph', crop: [918, 236, 480, 562], label: '17 notes, 16 links' },
    { g: [4, 3, 5, 3], shot: 'story', crop: [872, 150, 560, 315], label: 'notes/Hooks.md' },
    { g: [4, 6, 4, 2], shot: 'clips', crop: [872, 524, 556, 261], label: 'clips/' },
    { g: [8, 6, 4, 2], shot: 'settings', crop: [484, 232, 472, 221], label: 'Ctrl+,' }
  ];
  var GX = 12, GY = 8;

  /* The scroll each step takes. */
  var FLAT = 90, REST = 36, MORPH = 100, CRACK = 56, FLIP = 110, HOLD = 84;
  var at = FLAT, morphAt = [];
  SEQ.forEach(function (_, i) { at += REST; if (i < SEQ.length - 1) { morphAt.push(at); at += MORPH; } });
  var crackAt = at, flipAt = at + CRACK, TOTAL = flipAt + FLIP + HOLD;
  function state(y) {
    var st = { h: S.clamp(y / FLAT, 0, 1), seg: -1, t: 0, photo: 0, crack: S.clamp((y - crackAt) / CRACK, 0, 1), flip: S.clamp((y - flipAt) / FLIP, 0, 1) };
    for (var i = 0; i < morphAt.length; i++) {
      if (y >= morphAt[i] + MORPH) st.photo = i + 1;
      else if (y > morphAt[i]) { st.seg = i; st.t = (y - morphAt[i]) / MORPH; st.photo = i; break; }
    }
    return st;
  }

  /* ---------- what is on the card ---------- */
  var imgs = SEQ.map(function (key) {
    var img = document.createElement('img');
    img.alt = ''; img.decoding = 'async'; img.draggable = false; img.src = url(key);
    screen.appendChild(img);
    return img;
  });
  var cells = CELLS.map(function (c, i) {
    var el = document.createElement('div');
    el.className = 'cell';
    el.style.left = (c.g[0] / GX * 100) + '%'; el.style.top = (c.g[1] / GY * 100) + '%';
    el.style.width = (c.g[2] / GX * 100) + '%'; el.style.height = (c.g[3] / GY * 100) + '%';
    el.innerHTML = '<div class="cell-in"><i class="cf"></i><i class="cb"><b></b></i></div>';
    var front = S.qs('.cf', el), back = S.qs('.cb', el);
    /* The front: this cell's share of the last photograph. */
    front.style.backgroundImage = 'url("' + url(SEQ[SEQ.length - 1]) + '")';
    front.style.backgroundSize = (GX / c.g[2] * 100) + '% ' + (GY / c.g[3] * 100) + '%';
    front.style.backgroundPosition = (c.g[2] < GX ? c.g[0] / (GX - c.g[2]) * 100 : 0) + '% ' + (c.g[3] < GY ? c.g[1] / (GY - c.g[3]) * 100 : 0) + '%';
    back.style.backgroundImage = 'url("' + url(c.shot) + '")';
    S.qs('b', el).textContent = c.label;
    cellsEl.appendChild(el);
    /* Cells turn over one after another, from the top left. */
    return { el: el, inner: S.qs('.cell-in', el), back: back, c: c, order: (c.g[0] + c.g[1] * 1.2) / (GX + GY * 1.2), dir: i % 2 ? -1 : 1 };
  });

  /* ---------- the plates ---------- */
  var plates = [];
  function plate(num, title, body, photo) {
    var el = document.createElement('div');
    el.className = 'plate';
    el.innerHTML = (photo ? '<img alt="">' : '') + '<div class="cap-num"></div><h2 class="cap-title"></h2><p class="cap-body"></p>';
    if (photo) S.qs('img', el).src = photo;
    S.qs('.cap-num', el).textContent = num;
    S.qs('.cap-title', el).textContent = title || '';
    S.qs('.cap-body', el).textContent = body || '';
    slot.appendChild(el);
    return el;
  }
  function fill(text) { return String(text || '').replace(/\{count\}/g, SH.keys.length).replace(/\{version\}/g, S.brand.version); }
  function drawWords() {
    var shots = S.t('shots') || [], parts = S.t('parts') || {}, word = String(S.t('photo') || 'Photo').toUpperCase();
    slot.innerHTML = '';
    plates = shots.slice(0, SEQ.length).map(function (sh, i) { return plate(word + ' ' + (i + 1) + ' / ' + SEQ.length, sh.title, sh.body, still && i ? url(SEQ[i]) : null); });
    if (!still) plates.push(plate(String(parts.num || '').toUpperCase(), parts.title, parts.body));
    var eyebrow = S.qs('#heroEyebrow');
    eyebrow.innerHTML = '<b></b>';
    S.qs('b', eyebrow).textContent = S.brand.name;
    eyebrow.appendChild(document.createTextNode('  ' + S.brand.version + '  ·  ' + ((S.t('end') || {}).status || '')));
    var wt = S.qs('#wallPlate .cap-title'), wb = S.qs('#wallPlate .cap-body');
    if (wt) wt.textContent = fill(S.t('wall.title'));
    if (wb) wb.textContent = fill(S.t('wall.body'));
    var wn = S.qs('#wallNum');
    if (wn) wn.textContent = word + ' 1 – ' + SH.keys.length;
    shownPlate = -2;
  }
  var shownPlate = -2;

  /* ---------- the dots and the particles ---------- */
  var DCOLS = 128, DROWS = 80;        /* the dot matrix */
  var COLS = 240, ROWS = 150;         /* the particles */
  var BLEED = 1.44;                   /* the canvas is this much larger than the card (landing.css: .hero-fx) */
  var points = still ? null : S.Points(fx);
  var dots = [], grids = [], morphs = [];
  function rnd(seed) { var s = seed; return function () { s = (s * 16807) % 2147483647; return s / 2147483647; }; }
  /* A photograph as a grid of dots. Each dot's turn in the wave runs from the top left to the bottom right. */
  function makeDots(px) {
    var n = DCOLS * DROWS, r = rnd(11), d = { from: new Float32Array(n * 2), to: new Float32Array(n * 2), col0: new Float32Array(n * 3), col1: new Float32Array(n * 3), rnd: new Float32Array(n * 4) };
    for (var i = 0; i < n; i++) {
      var x = (i % DCOLS + .5) / DCOLS, y = (Math.floor(i / DCOLS) + .5) / DROWS;
      d.from[i * 2] = d.to[i * 2] = x; d.from[i * 2 + 1] = d.to[i * 2 + 1] = y;
      for (var k = 0; k < 3; k++) d.col0[i * 3 + k] = d.col1[i * 3 + k] = px[i * 4 + k] / 255;
      d.rnd[i * 4] = (x * .6 + y * .4) * .9 + r() * .1; d.rnd[i * 4 + 1] = r(); d.rnd[i * 4 + 2] = r(); d.rnd[i * 4 + 3] = r();
    }
    return d;
  }
  /* Two photographs as one set of particles: each leaves its place in the first and lands on the same place in the second, a wave from the left. */
  function makeMorph(a, b, seed) {
    var n = COLS * ROWS, r = rnd(seed), d = { from: new Float32Array(n * 2), to: new Float32Array(n * 2), col0: new Float32Array(n * 3), col1: new Float32Array(n * 3), rnd: new Float32Array(n * 4) };
    for (var i = 0; i < n; i++) {
      var x = (i % COLS + .5) / COLS, y = (Math.floor(i / COLS) + .5) / ROWS;
      d.from[i * 2] = d.to[i * 2] = x; d.from[i * 2 + 1] = d.to[i * 2 + 1] = y;
      for (var k = 0; k < 3; k++) { d.col0[i * 3 + k] = a[i * 4 + k] / 255; d.col1[i * 3 + k] = b[i * 4 + k] / 255; }
      d.rnd[i * 4] = x * KX + y * KY + r() * .1; d.rnd[i * 4 + 1] = r(); d.rnd[i * 4 + 2] = r(); d.rnd[i * 4 + 3] = r();
    }
    return d;
  }
  if (points) {
    SEQ.forEach(function (key, i) {
      var src = SH.samples[key];
      if (!src) return;
      S.sample(src, DCOLS, DROWS, function (px) { if (px) dots[i] = makeDots(px); if (i === 0) begin(!!px); });
      S.sample(src, COLS, ROWS, function (px) {
        if (!px) return;
        grids[i] = px;
        if (grids[i - 1] && !morphs[i - 1]) morphs[i - 1] = makeMorph(grids[i - 1], px, 31 + i);
        if (grids[i + 1] && !morphs[i]) morphs[i] = makeMorph(px, grids[i + 1], 32 + i);
      });
    });
  }

  /* The dot matrix the first photograph appears as. */
  var REVEAL = 3, revealAt = -1, revealed = !points, fade = 0;
  function begin(ok) {
    if (!ok || !points.ok) { revealed = true; return; }
    revealAt = performance.now() + 250;
  }
  if (!points || !SH.samples[SEQ[0]]) revealed = true;
  /* If nothing has come by then, the photograph is shown as it is. */
  window.setTimeout(function () { if (revealAt < 0) revealed = true; }, 2500);

  /* The lens: where the pointer is over the card, as shares of the photograph. */
  var lens = { x: .5, y: .5, on: false, w: 0 };
  screen.addEventListener('pointermove', function (e) {
    lens.x = e.offsetX / Math.max(1, screen.clientWidth); lens.y = e.offsetY / Math.max(1, screen.clientHeight); lens.on = e.pointerType !== 'touch';
  });
  screen.addEventListener('pointerleave', function () { lens.on = false; });
  /* The card moves under a pointer that is still: the lens waits for the pointer to move again. */
  window.addEventListener('scroll', function () { lens.on = false; }, { passive: true });

  /* ---------- sizes ---------- */
  var vw = 0, vh = 0, cw = 0, ch = 0, cx = 0, restY = 0, heroY = 0, PLATE = 300, M = 28, slotY = 0;
  function measure() {
    vw = pin.clientWidth; vh = window.innerHeight;
    if (still) {
      card.style.width = ''; card.style.height = (card.clientWidth / RATIO) + 'px';
      imgs.forEach(function (img, i) { img.style.opacity = i ? '0' : '1'; });
      return;
    }
    var areaL = vw >= 1180 ? M + PLATE + 30 : M, areaR = vw - M;
    cw = Math.round(Math.min(areaR - areaL, RATIO * vh * .8, 1280));
    ch = Math.round(cw / RATIO);
    cx = areaL + (areaR - areaL - cw) / 2;
    restY = (vh - ch) / 2;
    heroY = Math.max(vh * .43, head.offsetTop + head.offsetHeight + 36);
    slotY = Math.min(vh * .6, vh - 250);
    card.style.width = cw + 'px'; card.style.height = ch + 'px';
    if (points) points.fit();
    /* A cell's back shows its part as large as the cell allows. */
    cells.forEach(function (o) {
      var w = o.c.g[2] / GX * cw, h = o.c.g[3] / GY * ch, c = o.c.crop, k = Math.max(w / c[2], h / c[3]);
      o.back.style.backgroundSize = (PW * k).toFixed(1) + 'px ' + (PH * k).toFixed(1) + 'px';
      o.back.style.backgroundPosition = (-(c[0] * k) + (w - c[2] * k) / 2).toFixed(1) + 'px ' + (-(c[1] * k) + (h - c[3] * k) / 2).toFixed(1) + 'px';
      o.dx = (o.c.g[0] + o.c.g[2] / 2) / GX - .5; o.dy = (o.c.g[1] + o.c.g[3] / 2) / GY - .5;
    });
  }

  /* The band of particles crosses a photograph from the left, a little ahead at the top. KX and KY say
     how a place's turn depends on where it is; WAIT is the share of a change before the last particle
     starts and FLY the share one flight takes (a small FLY is a narrow band); EDGE is where the
     photographs are cut. */
  var KX = .84, KY = .06, WAIT = .74, FLY = .26, EDGE = .012;
  function ahead(t) {       /* the old photograph: what the band has not reached */
    var c = t / WAIT + EDGE;
    return 'polygon(' + (c / KX * 100).toFixed(2) + '% 0, 101% 0, 101% 100%, ' + ((c - KY) / KX * 100).toFixed(2) + '% 100%)';
  }
  function behind(t) {      /* the new one: what the band has left */
    var c = (t - FLY) / WAIT - .1 - EDGE;
    return 'polygon(0 0, ' + (c / KX * 100).toFixed(2) + '% 0, ' + ((c - KY) / KX * 100).toFixed(2) + '% 100%, 0 100%)';
  }

  /* ---------- every frame ---------- */
  var ys = -1, clock = 0, drew = false, cut = false;
  var SC = [1 / BLEED, 1 / BLEED], lineEl = S.qs('line', lineSvg), endEl = S.qs('rect', lineSvg);
  function frame(dt) {
    clock += dt;
    var top = scene.getBoundingClientRect().top, y = S.clamp(-top / vh * 100, 0, TOTAL);
    ys = ys < 0 ? y : ys + (y - ys) * (1 - Math.exp(-dt * 9));
    if (Math.abs(y - ys) < .02) ys = y;
    var st = state(ys), e = S.smooth(0, 1, st.h), crack = S.smooth(0, 1, st.crack);

    /* The scroll card: tilted back under the heading, then flat in its place. */
    var x = S.lerp((vw - cw) / 2, cx, e), yy = S.lerp(heroY, restY, e), sc = S.lerp(1.05, 1, e) * (1 - .04 * crack);
    card.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + yy.toFixed(1) + 'px,0) rotateX(' + (20 * (1 - e)).toFixed(3) + 'deg) scale(' + sc.toFixed(4) + ')';
    head.style.transform = 'translate3d(0,' + (-100 * e).toFixed(1) + 'px,0)';
    head.style.opacity = (1 - S.smooth(.3, .78, st.h)).toFixed(3);
    cue.style.opacity = (1 - S.smooth(0, .25, st.h)).toFixed(3);

    /* Which photographs show sharp. During a change the old one is still there ahead of the band of
       particles and the new one is already there behind it; the band itself is the canvas. */
    var band = st.seg >= 0 && morphs[st.seg] && points && points.ok, one = st.seg >= 0 ? (st.t < .5 ? st.seg : st.seg + 1) : st.photo;
    imgs.forEach(function (img, i) {
      var o = '0', clip = '';
      if (revealed && band && i === st.seg) { o = '1'; clip = ahead(st.t); }
      else if (revealed && band && i === st.seg + 1) { o = '1'; clip = behind(st.t); }
      else if (revealed && !band && i === one) o = '1';
      if (img.style.opacity !== o) img.style.opacity = o;
      if (img.dataset.clip !== clip) { img.dataset.clip = clip; img.style.clipPath = clip || 'none'; }
    });

    /* The canvas: the first appearance, a change, or the lens. */
    lens.w += ((lens.on && revealed && st.seg < 0 && st.crack <= 0 ? 1 : 0) - lens.w) * Math.min(1, dt * 7);
    if (points && points.ok) {
      if (!revealed) {
        var tt = revealAt < 0 ? 0 : S.clamp((performance.now() - revealAt) / 1000 / REVEAL, 0, 1);
        if (revealAt >= 0 && dots[0]) {
          points.set(dots[0]);
          points.draw({ mode: 1, wave: -.1 + 1.82 * tt, ground: 1, time: clock, size: cw / DCOLS + .6, scale: SC, ratio: RATIO });
          drew = true;
          if (tt >= 1) { revealed = true; fade = 1; }
        }
      } else if (fade > 0 && dots[0]) {
        /* The full dots give way to the photograph itself. */
        fade = Math.max(0, fade - dt / .45);
        points.set(dots[0]);
        points.draw({ mode: 1, wave: 2, ground: 1, alpha: fade, time: clock, size: cw / DCOLS + .6, scale: SC, ratio: RATIO });
        drew = true;
      } else if (st.seg >= 0 && morphs[st.seg]) {
        points.set(morphs[st.seg]);
        points.draw({ mode: 0, t: st.t, scatter: .085, seed: st.seg * 2.1, sweep: [KX, KY, WAIT, FLY], time: clock, size: cw / COLS * 1.16, scale: SC, ratio: RATIO });
        drew = true;
      } else if (lens.w > .01 && dots[st.photo]) {
        points.set(dots[st.photo]);
        points.draw({ mode: 1, wave: 2, ground: 0, lens: [lens.x, lens.y, .17, lens.w], time: clock, size: cw / DCOLS + .6, scale: SC, ratio: RATIO });
        drew = true;
      } else if (drew) { points.clear(); drew = false; }
    }

    /* The cut. The cells stand where the photograph was, so nothing jumps when they take over. */
    var on = st.crack > 0;
    if (on !== cut) {
      cut = on;
      cellsEl.style.visibility = on ? 'visible' : 'hidden';
      screen.style.visibility = on ? 'hidden' : 'visible';
    }
    frameEl.style.opacity = (1 - crack).toFixed(3);
    if (on) {
      cellsEl.style.setProperty('--gap', (5 * crack).toFixed(2));
      cellsEl.style.setProperty('--round', (9 * crack).toFixed(2));
      cells.forEach(function (o) {
        var f = S.smooth(0, 1, S.clamp((st.flip - o.order * .56) / .44, 0, 1)), up = Math.sin(Math.PI * f);
        o.el.style.transform = 'translate3d(' + (o.dx * cw * .05 * crack).toFixed(1) + 'px,' + (o.dy * ch * .05 * crack).toFixed(1) + 'px,' + (up * 60).toFixed(1) + 'px)';
        o.inner.style.transform = 'rotateY(' + (o.dir * 180 * f).toFixed(2) + 'deg)';
      });
    }

    /* The plate of the photograph in view, and its line. */
    var p = -1, vis = 0;
    if (st.crack > .35) { p = SEQ.length; vis = S.smooth(.35, .7, st.crack); }
    else if (st.seg >= 0) {
      if (st.t < .3) { p = st.seg; vis = 1 - S.smooth(.08, .3, st.t); } else if (st.t > .72) { p = st.seg + 1; vis = S.smooth(.72, .96, st.t); }
    } else { p = st.photo; vis = (p === 0 ? S.smooth(.7, 1, st.h) : 1) * (1 - S.smooth(0, .35, st.crack)); }
    if (p !== shownPlate) { plates.forEach(function (el, i) { if (i !== p) el.style.opacity = '0'; }); shownPlate = p; }
    var el = plates[p], an = ANCHOR[p];
    if (el) { el.style.opacity = vis.toFixed(3); el.style.transform = 'translate3d(0,' + (slotY + (1 - vis) * 10).toFixed(1) + 'px,0)'; }
    var ax = an ? cx + an[0] / PW * cw : 0, ay = an ? restY + an[1] / PH * ch : 0, fromX = M + PLATE, fromY = slotY + 26;
    if (an && el && ax > fromX + 16) {
      lineSvg.style.opacity = (vis * e).toFixed(3);
      lineEl.setAttribute('x1', fromX); lineEl.setAttribute('y1', fromY.toFixed(1)); lineEl.setAttribute('x2', ax.toFixed(1)); lineEl.setAttribute('y2', ay.toFixed(1));
      endEl.setAttribute('x', (ax - 3).toFixed(1)); endEl.setAttribute('y', (ay - 3).toFixed(1));
    } else lineSvg.style.opacity = '0';
  }

  /* ---------- the wall ---------- */
  var wallScene = S.qs('#wallScene'), wall = S.qs('#wall');
  var TW = 400, TH = 250, GAP = 26, NCOL = 9, NROW = 12, STEP = TH + GAP;
  var cols = [], belt = 0, speed = 30, want = 30, lastY = window.scrollY, push = 0;
  function buildWall() {
    wall.innerHTML = ''; cols = [];
    for (var c = 0; c < NCOL; c++) {
      var col = document.createElement('div');
      col.className = 'wall-col';
      col.style.transform = 'translate3d(' + ((c - (NCOL - 1) / 2) * (TW + GAP) - TW / 2) + 'px,0,0)';
      var tiles = [];
      for (var j = 0; j < NROW; j++) {
        var key = SH.keys[(j * 3 + c * 5) % SH.keys.length], holder = document.createElement('div');
        holder.style.cssText = 'position:absolute;left:0;top:0;transform-style:preserve-3d;will-change:transform';
        holder.innerHTML = '<div class="wall-tile" style="width:' + TW + 'px;height:' + TH + 'px"><b></b></div>';
        S.qs('.wall-tile', holder).style.backgroundImage = 'url("' + url(key) + '")';
        S.qs('b', holder).textContent = key + '.png';
        col.appendChild(holder);
        tiles.push(holder);
      }
      wall.appendChild(col);
      cols.push({ tiles: tiles, dir: c % 2 ? -1 : 1, phase: c * 97 });
    }
  }
  function wallFrame(dt) {
    var r = wallScene.getBoundingClientRect(), h = window.innerHeight;
    var w = S.clamp(-r.top / Math.max(1, r.height - h), 0, 1), near = S.clamp((h - r.top) / h, 0, 1);
    var y = window.scrollY, dy = y - lastY;
    lastY = y;
    push = push * .9 + Math.abs(dy) * 1.6;
    speed += (want - speed) * Math.min(1, dt * 5);
    belt += (speed + push) * dt;
    var span = NROW * STEP;
    cols.forEach(function (c) {
      c.tiles.forEach(function (t, j) {
        var at = (((j * STEP + c.dir * belt + c.phase) % span) + span) % span - span / 2;
        t.style.transform = 'translate3d(0,' + at.toFixed(1) + 'px,0)';
      });
    });
    /* The camera comes down toward the wall as the page moves. */
    var k = Math.max(window.innerWidth / 1500, .62);
    wall.style.transform = 'translate3d(0,' + S.lerp(120, -40, w).toFixed(1) + 'px,0) rotateX(' + S.lerp(60, 46, w).toFixed(2) + 'deg) rotateZ(' + S.lerp(-32, -18, w).toFixed(2) + 'deg) scale(' + (k * S.lerp(.86, 1.08, w) * S.lerp(.9, 1, near)).toFixed(4) + ')';
  }

  /* ---------- start ---------- */
  document.documentElement.classList.toggle('still', still);
  S.onLang(function () { drawWords(); measure(); });
  S.applyLang();          /* the heading's height decides where the card starts */
  window.addEventListener('resize', measure);
  if (still) return;
  scene.style.height = (TOTAL + 100) + 'vh';
  buildWall();
  wall.addEventListener('pointerover', function (e) { if (e.target.closest && e.target.closest('.wall-tile')) want = 0; });
  wall.addEventListener('pointerout', function () { want = 30; });
  function watch(el, fn, margin) {
    if (!('IntersectionObserver' in window)) { S.ticker.add(fn); return; }
    new IntersectionObserver(function (entries) {
      if (entries[0].isIntersecting) { lastY = window.scrollY; S.ticker.add(fn); } else S.ticker.remove(fn);
    }, { rootMargin: margin }).observe(el);
  }
  watch(scene, frame, '100px');
  watch(wallScene, wallFrame, '300px');
})();
