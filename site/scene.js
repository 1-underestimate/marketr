/* scene.js: the 3D hero. Pure CSS 3D transforms driven by JS (no WebGL).
   A whiteboard tilted in perspective; pieces land on it with springs in one
   continuous shot; on scroll the board flattens, grows and becomes the demo window.
   Depends on window.Marktr (main.js) and, for the hand-off, window.MarktrDemo (demo.js). */
(function () {
  'use strict';

  var M = window.Marktr;
  var doc = document;
  var board = doc.getElementById('board');
  var stage = doc.getElementById('stage');
  var sticky = doc.getElementById('morphSticky');
  var track = sticky ? sticky.parentNode : null;
  var heroCopy = doc.getElementById('heroCopy');
  var demoHead = doc.getElementById('demo');
  var app = doc.getElementById('app');
  var hint = doc.getElementById('scrollHint');
  if (!M || !board || !stage) return;

  var Spring = M.Spring;
  var SP = M.SPRINGS;
  var clamp = M.clamp;
  var lerp = M.lerp;
  var smooth = M.smooth;
  var RM = M.isReduced();

  /* ---------- tuning ---------- */
  var BW = 1120, BH = 720;          /* board size in board pixels */
  var TILT_X = 56, TILT_Z = -30;    /* resting camera angle, degrees */
  var POINTER_X = 4, POINTER_Z = 6; /* how far the pointer turns the board, degrees */
  var DRIFT_Z = 1.4, DRIFT_X = 0.8; /* idle camera drift, degrees */
  var FOOT_W = 1330, FOOT_H = 700;  /* projected footprint of the tilted board at scale 1 */
  var BOB = 3;                      /* idle bob, px */
  var FLIGHT_EVERY = 8;             /* seconds between repeated clip flights */
  /* scroll phases (0..1 of the hero track) */
  var PH = {
    copyOut:  [0.0, 0.16],  /* headline leaves */
    lift:     [0.0, 0.26],  /* board rises to the centre */
    flatten:  [0.16, 0.78], /* rotateX/rotateZ to 0, board grows to the window rect */
    pieces:   [0.42, 0.68], /* pieces fade away */
    skeleton: [0.5, 0.8],   /* the app's outline appears on the board */
    demoIn:   [0.8, 0.9],   /* the real demo fades in on top */
    boardOut: [0.88, 0.95], /* the board fades out under it */
    reveal:   0.9           /* the demo becomes usable from here */
  };

  var morph = !RM && !!(track && sticky && app && heroCopy);
  if (morph) doc.documentElement.classList.add('js-morph');

  /* ---------- build ---------- */
  function el(tag, cls, parent, text) {
    var e = doc.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    if (parent) parent.appendChild(e);
    return e;
  }
  function px(n) { return n + 'px'; }
  function place(e, x, y, w, h) { e.style.left = px(x); e.style.top = px(y); e.style.width = px(w); e.style.height = px(h); }

  board.innerHTML = '';
  var bShadow = el('div', 'board-shadow', board);
  var bSide2 = el('div', 'board-side s2', board);
  var bSide1 = el('div', 'board-side s1', board);
  var face = el('div', 'board-face', board);
  var grid = el('div', 'board-grid', face);
  var tint = el('div', 'board-tint', face);
  var skel = el('div', 'board-skel', face);
  var gridOn = new Spring(0, { stiffness: 40, damping: 14, precision: 0.002 });

  var pieces = [];
  function piece(cls, x, y, w, h, opts) {
    opts = opts || {};
    var sh = el('div', 'pc-shadow' + (opts.round ? ' round' : ''), board);
    place(sh, x, y, w, h);
    var p = el('div', 'pc ' + cls, board);
    place(p, x, y, w, h);
    if (opts.slab !== false) { el('div', 'pc-edge e2', p); el('div', 'pc-edge e1', p); }
    var f = opts.slab === false ? null : el('div', 'pc-face', p);
    var o = {
      el: p, face: f, sh: sh, x: x, y: y, w: w, h: h,
      rest: opts.rest == null ? 10 : opts.rest,
      z: new Spring(opts.from == null ? 240 : opts.from, { stiffness: SP.land.stiffness, damping: SP.land.damping, precision: 0.05 }),
      s: new Spring(0.92, { stiffness: SP.land.stiffness, damping: SP.land.damping, precision: 0.0005 }),
      o: new Spring(0, { stiffness: 200, damping: 26, precision: 0.002 }),
      phase: pieces.length * 1.7,
      bob: opts.bob == null ? 1 : opts.bob,
      abs: !!opts.abs,
      landedAt: -1
    };
    pieces.push(o);
    return o;
  }
  function land(pc) {
    pc.landedAt = clock;
    pc.o.set(1);
    pc.z.set(0);
    pc.s.set(1);
  }

  /* (f) the cube: drops first and bounces */
  var CUBE = 104;
  var cube = piece('pc-cube', 912, 104, CUBE, CUBE, { slab: false, rest: 6, from: 560, abs: true, round: false, bob: 1.4 });
  cube.z.config(SP.drop);
  ['front', 'back', 'left', 'right'].forEach(function (s) { el('div', 'cube-side cube-' + s, cube.el); });
  var cubeTop = el('div', 'cube-top', cube.el);
  cubeTop.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13.5 5h5v9l-2.5-1.8-2.5 1.8z"/></svg>';

  /* (a) three feed columns of post cards */
  var COLS = [
    { name: 'Instagram', posts: ['m', 't', 'm', 't'] },
    { name: 'X', posts: ['t', 't', 't', 'm'] },
    { name: 'TikTok', posts: ['m', 'm', 't'] }
  ];
  var columns = [];
  var srcPost = null;
  COLS.forEach(function (c, i) {
    var pc = piece('pc-col', 56 + i * 144, 64, 128, 592, { from: 260 });
    var head = el('div', 'bc-head', pc.face);
    el('span', 'bc-dot', head);
    el('span', 'bc-name', head, c.name);
    c.posts.forEach(function (kind, j) {
      var post = el('div', 'bp' + (kind === 'm' ? ' bp-m' : ''), pc.face);
      var row = el('div', 'bp-row', post);
      el('span', 'bp-av', row);
      el('span', 'bp-name', row);
      if (kind === 'm') el('div', 'bp-media', post);
      el('i', 'bp-l1', post);
      el('i', 'bp-l2', post);
      if (i === 1 && j === 1) { post.classList.add('bp-src'); srcPost = post; }
    });
    columns.push(pc);
  });

  /* (c) the note the clip becomes */
  var note = piece('pc-note', 528, 64, 300, 196, { from: 120 });
  el('div', 'bn-path', note.face, 'clips/2026-12-01 Hook ideas.md');
  el('div', 'bn-title', note.face, 'Hook ideas');
  var q = el('div', 'bn-quote', note.face);
  el('i', null, q); el('i', 'short', q);
  el('div', 'bn-link', note.face, 'https://example.com/hook-ideas');
  var from = el('div', 'bn-from', note.face);
  el('span', null, from, 'Linked from');
  el('b', null, from, 'Hooks');

  /* (b) the clip card that lifts off a post and flies to the note */
  var CLIP_W = 112, CLIP_H = 54;   /* the size of a text post card in a column */
  var clipCard = piece('pc-clip', 0, 0, CLIP_W, CLIP_H, { from: 0, bob: 0 });
  var cq = el('div', 'bp-row', clipCard.face);
  el('span', 'bp-av', cq); el('span', 'bp-name', cq);
  el('i', 'bp-l1', clipCard.face); el('i', 'bp-l2', clipCard.face);
  var clipMark = el('span', 'clip-mark', clipCard.face);
  clipMark.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 2.5h7v11L8 11l-3.5 2.5z"/></svg>';
  clipCard.sh.classList.add('clip-sh');

  /* (d) storyboard strip of three panels that flip up */
  var story = piece('pc-story', 528, 296, 380, 150, { from: 200 });
  el('div', 'bs-label', story.face, 'Storyboard');
  var panels = [];
  for (var pi = 0; pi < 3; pi++) {
    var pan = el('div', 'bs-panel', story.el);
    place(pan, 16 + pi * 120, 44, 104, 82);
    var panelFrame = el('div', 'bs-frame', pan);
    el('span', 'bs-num', panelFrame, String(pi + 1));
    el('i', 'bs-cap', pan);
    panels.push({ el: pan, a: new Spring(0, { stiffness: SP.land.stiffness, damping: 15, precision: 0.05 }) });
  }

  /* (e) a small graph whose edges draw themselves */
  var graph = piece('pc-graph', 528, 478, 544, 178, { from: 180 });
  el('div', 'bs-label', graph.face, 'Graph');
  var GN = [[70, 96], [180, 52], [300, 112], [420, 58], [492, 128], [236, 150]];
  var GE = [[0, 1], [1, 2], [2, 3], [3, 4], [1, 3], [2, 5]];
  var gEdges = GE.map(function (e) {
    var a = GN[e[0]], b = GN[e[1]];
    var dx = b[0] - a[0], dy = b[1] - a[1];
    var line = el('span', 'g-e' + (e[1] === 5 ? ' new' : ''), graph.face);
    line.style.left = px(a[0]); line.style.top = px(a[1]);
    line.style.width = px(Math.sqrt(dx * dx + dy * dy));
    line.style.transform = 'rotate(' + Math.atan2(dy, dx) + 'rad)';
    var inner = el('i', null, line);
    var s = new Spring(0, { stiffness: 160, damping: 22, precision: 0.002, onUpdate: function (x) { inner.style.transform = 'scaleX(' + Math.max(0, x) + ')'; } });
    s.onUpdate(0);
    return s;
  });
  var gNodes = GN.map(function (n, i) {
    var dot = el('span', 'g-n' + (i === 5 ? ' new' : '') + (i === 2 ? ' big' : ''), graph.face);
    dot.style.left = px(n[0]); dot.style.top = px(n[1]);
    var s = new Spring(0, { stiffness: SP.pop.stiffness, damping: SP.pop.damping, precision: 0.002, onUpdate: function (x) { dot.style.transform = 'translate(-50%,-50%) scale(' + Math.max(0, x) + ')'; } });
    s.onUpdate(0);
    return s;
  });

  /* UI pieces: a Clip button, a section chip, a folder count */
  var pills = [];
  var p1 = piece('pc-pill pp-clip', 936, 300, 124, 40, { from: 160 });
  p1.face.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 2.5h7v11L8 11l-3.5 2.5z"/></svg><span>Clip</span>';
  var p2 = piece('pc-pill pp-sec', 936, 356, 124, 36, { from: 160 });
  p2.face.innerHTML = '<b>1</b><span>Social</span>';
  var p3 = piece('pc-pill pp-count', 936, 408, 124, 36, { from: 160 });
  p3.face.innerHTML = '<span>clips/</span><b class="pp-n">3</b>';
  var countEl = p3.face.querySelector('.pp-n');
  pills.push(p1, p2, p3);

  /* the clip card starts on its source post */
  var srcX = 0, srcY = 0;
  function measureSource() {
    if (!srcPost) return;
    var col = columns[1];
    srcX = col.x + srcPost.offsetLeft;
    srcY = col.y + srcPost.offsetTop;
    clipCard.x = srcX; clipCard.y = srcY;
    place(clipCard.el, srcX, srcY, CLIP_W, CLIP_H);
    place(clipCard.sh, srcX, srcY, CLIP_W, CLIP_H);
  }

  /* ---------- choreography (scene clock, paused off screen) ---------- */
  var clock = 0;
  var events = [];
  function at(time, fn) { events.push({ t: time, fn: fn }); events.sort(function (a, b) { return a.t - b.t; }); }
  function after(sec, fn) { at(clock + sec, fn); }

  var flight = {
    lift: new Spring(0, { stiffness: 300, damping: 22, precision: 0.002 }),
    p: new Spring(0, { stiffness: SP.flight.stiffness, damping: SP.flight.damping, precision: 0.002 }),
    busy: false, arrived: false, first: true
  };
  var clips = 3;
  var nextFlight = Infinity;

  function startFlight() {
    if (flight.busy) return;
    flight.busy = true;
    flight.arrived = false;
    if (srcPost) { srcPost.classList.remove('pulse'); void srcPost.offsetWidth; srcPost.classList.add('pulse'); }
    after(0.3, function () { flight.lift.set(1); });
    after(0.5, function () { flight.p.set(1); });
  }
  function arrive() {
    flight.arrived = true;
    if (flight.first) { land(note); flight.first = false; }
    else { note.z.set(0, -110); }     /* a small dip when another clip lands */
    clips++;
    if (countEl) countEl.textContent = String(clips);
    p3.z.set(0, -90);
    after(0.5, function () {
      flight.lift.jump(0);
      flight.p.jump(0);
      flight.busy = false;
    });
  }

  at(0.0, function () { land(cube); });
  at(0.35, function () { gridOn.set(1); });
  columns.forEach(function (c, i) { at(0.65 + i * 0.08, function () { land(c); }); });
  pills.forEach(function (p, i) { at(1.25 + i * 0.07, function () { land(p); }); });
  at(1.55, function () { startFlight(); });
  at(2.9, function () { land(story); });
  panels.forEach(function (p, i) { at(3.08 + i * 0.09, function () { p.a.set(1); }); });
  at(3.45, function () { land(graph); });
  gNodes.forEach(function (n, i) { if (i < 5) at(3.6 + i * 0.07, function () { n.set(1); }); });
  gEdges.forEach(function (e, i) { if (i < 5) at(3.75 + i * 0.07, function () { e.set(1); }); });
  at(4.3, function () { gNodes[5].set(1); gEdges[5].set(1); });
  at(4.6, function () { nextFlight = clock + FLIGHT_EVERY; });

  /* ---------- camera ---------- */
  var camX = new Spring(0, { stiffness: SP.camera.stiffness, damping: SP.camera.damping, precision: 0.001 });
  var camZ = new Spring(0, { stiffness: SP.camera.stiffness, damping: SP.camera.damping, precision: 0.001 });
  var finePointer = window.matchMedia ? window.matchMedia('(pointer: fine)').matches : true;
  if (!RM && finePointer) {
    window.addEventListener('pointermove', function (e) {
      if (!running) return;
      var nx = (e.clientX / window.innerWidth) * 2 - 1;
      var ny = (e.clientY / window.innerHeight) * 2 - 1;
      camZ.set(nx * POINTER_Z);
      camX.set(-ny * POINTER_X);
    }, { passive: true });
  }

  /* ---------- layout ---------- */
  var L = { W: 0, H: 0, s0: 0.5, y0: 0, s1: 0.6, y1: 0, dx: 0, dy: 0, dsx: 1, dsy: 1 };
  var navH = 64;

  function measure() {
    measureSource();
    if (morph) {
      var W = sticky.clientWidth, H = sticky.clientHeight;
      L.W = W; L.H = H;
      var nav = doc.getElementById('nav');
      navH = nav ? nav.offsetHeight : 64;
      var copyBottom = heroCopy.offsetTop + heroCopy.offsetHeight;
      var avail = Math.max(H - copyBottom - 12, H * 0.28);
      L.s0 = Math.min(W * 0.98 / FOOT_W, avail * 1.22 / FOOT_H, 1.1);
      L.y0 = copyBottom + avail / 2 - H / 2 + 8;
      L.s1 = Math.min(W * 0.94 / FOOT_W, (H - navH) * 0.86 / FOOT_H, 1.3);
      L.y1 = navH / 2;
      var sr = sticky.getBoundingClientRect();
      var ar = app.getBoundingClientRect();
      L.dx = ar.left + ar.width / 2 - (sr.left + W / 2);
      L.dy = ar.top + ar.height / 2 - (sr.top + H / 2);
      L.dsx = ar.width / BW;
      L.dsy = ar.height / BH;
      buildSkeleton(ar);
    } else {
      L.W = stage.clientWidth; L.H = stage.clientHeight;
      L.s0 = Math.min(L.W * 0.98 / FOOT_W, L.H / FOOT_H, 1.1);
    }
  }

  /* The app's outline, drawn on the board in the board's own coordinates,
     so that when the board lies flat it matches the demo window exactly. */
  function buildSkeleton(ar) {
    skel.innerHTML = '';
    if (!ar.width || !ar.height) return;
    var parts = app.querySelectorAll('.app-top, .app-sections, .app-rail, .app-tree, .pane, .app-switch, .app-status');
    Array.prototype.forEach.call(parts, function (n) {
      var r = n.getBoundingClientRect();
      if (!r.width || !r.height) return;
      var kind = n.classList.contains('pane') || n.classList.contains('app-tree') ? 'card' : n.classList.contains('app-rail') ? 'rail' : 'bar';
      var d = el('div', 'sk sk-' + kind, skel);
      d.style.left = ((r.left - ar.left) / ar.width * 100) + '%';
      d.style.top = ((r.top - ar.top) / ar.height * 100) + '%';
      d.style.width = (r.width / ar.width * 100) + '%';
      d.style.height = (r.height / ar.height * 100) + '%';
    });
  }

  function progress() {
    if (!morph) return 0;
    var total = track.offsetHeight - sticky.offsetHeight;
    if (total <= 0) return 0;
    return clamp(-track.getBoundingClientRect().top / total, 0, 1);
  }

  /* ---------- render ---------- */
  var revealed = null;
  function setRevealed(on) {
    if (revealed === on) return;
    revealed = on;
    if (window.MarktrDemo) window.MarktrDemo.setRevealed(on);
    if (heroCopy) heroCopy.inert = morph && on;
  }

  function render() {
    var p = progress();
    var a = smooth(PH.lift[0], PH.lift[1], p);
    var e = smooth(PH.flatten[0], PH.flatten[1], p);
    var tilt = 1 - e;
    var driftZ = RM ? 0 : Math.sin(clock * 0.23) * DRIFT_Z;
    var driftX = RM ? 0 : Math.sin(clock * 0.31 + 1.2) * DRIFT_X;
    var rx = (TILT_X + camX.x + driftX) * tilt;
    var rz = (TILT_Z + camZ.x + driftZ) * tilt;
    var tx, ty, sx, sy;
    if (morph) {
      var s = lerp(L.s0, L.s1, a);
      tx = lerp(0, L.dx, e);
      ty = lerp(lerp(L.y0, L.y1, a), L.dy, e);
      sx = lerp(s, L.dsx, e);
      sy = lerp(s, L.dsy, e);
    } else {
      tx = 0; ty = 0; sx = sy = L.s0;
    }
    board.style.transform = 'translate3d(' + tx.toFixed(2) + 'px,' + ty.toFixed(2) + 'px,0) scale3d(' + sx.toFixed(4) + ',' + sy.toFixed(4) + ',' + ((sx + sy) / 2).toFixed(4) + ') rotateX(' + rx.toFixed(3) + 'deg) rotateZ(' + rz.toFixed(3) + 'deg)';

    var boardVis = 1 - smooth(PH.boardOut[0], PH.boardOut[1], p);
    var piecesVis = 1 - smooth(PH.pieces[0], PH.pieces[1], p);
    var sk = smooth(PH.skeleton[0], PH.skeleton[1], p);
    board.style.opacity = boardVis.toFixed(3);
    bShadow.style.opacity = (tilt * 0.9).toFixed(3);
    bSide1.style.opacity = bSide2.style.opacity = tilt.toFixed(3);
    grid.style.opacity = (clamp(gridOn.x, 0, 1) * (1 - smooth(0.38, 0.66, p))).toFixed(3);
    tint.style.opacity = sk.toFixed(3);
    skel.style.opacity = sk.toFixed(3);

    if (morph) {
      var copyOut = smooth(PH.copyOut[0], PH.copyOut[1], p);
      heroCopy.style.opacity = (1 - copyOut).toFixed(3);
      heroCopy.style.transform = 'translate3d(0,' + (-a * 70).toFixed(2) + 'px,0)';
      heroCopy.style.visibility = copyOut > 0.995 ? 'hidden' : '';
      var d = smooth(PH.demoIn[0], PH.demoIn[1], p);
      app.style.opacity = d.toFixed(3);
      app.style.visibility = d < 0.005 ? 'hidden' : 'visible';
      if (demoHead) {
        demoHead.style.opacity = d.toFixed(3);
        demoHead.style.transform = 'translate3d(0,' + ((1 - d) * 14).toFixed(2) + 'px,0)';
      }
      if (hint) hint.style.opacity = (1 - smooth(0, 0.05, p)).toFixed(3);
      setRevealed(p >= PH.reveal);
      stage.style.visibility = boardVis < 0.005 ? 'hidden' : '';
    }

    if (boardVis < 0.005) return;

    /* pieces */
    var flat = tilt;
    for (var i = 0; i < pieces.length; i++) {
      var pc = pieces[i];
      if (pc === clipCard) continue;
      var w = pc.landedAt < 0 || RM ? 0 : clamp((clock - pc.landedAt - 0.7) / 1.2, 0, 1);
      var bob = Math.sin(clock * 1.25 + pc.phase) * BOB * pc.bob * w;
      var z = pc.abs ? Math.abs(pc.z.x) : pc.z.x;
      var zz = (pc.rest + z + bob) * flat;
      var op = clamp(pc.o.x, 0, 1) * piecesVis;
      pc.el.style.transform = 'translate3d(0,0,' + zz.toFixed(2) + 'px) scale(' + pc.s.x.toFixed(4) + ')';
      fade(pc, op);
      shadow(pc, Math.max(0, z + bob), op);
    }

    /* storyboard panels stand up */
    for (var j = 0; j < panels.length; j++) {
      var ang = -62 * panels[j].a.x * flat;
      panels[j].el.style.transform = 'translateZ(1px) rotateX(' + ang.toFixed(2) + 'deg)';
    }

    /* the clip card */
    var lift = clamp(flight.lift.x, 0, 1.2);
    var fp = flight.p.x;
    var qn = clamp(fp, 0, 1);
    var tgtX = note.x + note.w / 2 - CLIP_W / 2 - srcX;
    var tgtY = note.y + note.h / 2 - CLIP_H / 2 - srcY;
    var arcZ = Math.sin(Math.PI * qn) * 170;
    var cz = (clipCard.rest + 4 + lift * 26 + arcZ) * flat;
    var cs = flight.first ? lerp(1, 1.9, smooth(0.2, 1, qn)) : lerp(1, 0.55, smooth(0.4, 1, qn));
    var crot = Math.sin(Math.PI * qn) * -10;
    var cop = smooth(0, 0.35, lift) * (1 - smooth(0.82, 1, qn)) * piecesVis;
    clipCard.el.style.transform = 'translate3d(' + (tgtX * fp).toFixed(2) + 'px,' + (tgtY * fp).toFixed(2) + 'px,' + cz.toFixed(2) + 'px) rotateZ(' + crot.toFixed(2) + 'deg) scale(' + cs.toFixed(4) + ')';
    fade(clipCard, cop);
    clipCard.sh.style.opacity = (cop * 0.6 * (1 - qn * 0.5)).toFixed(3);
    clipCard.sh.style.transform = 'translate3d(' + (tgtX * fp + 8 + arcZ * 0.1).toFixed(2) + 'px,' + (tgtY * fp + 12 + arcZ * 0.16).toFixed(2) + 'px,1px) scale(' + (1 + arcZ * 0.002).toFixed(3) + ')';
    if (flight.busy && !flight.arrived && fp > 0.95) arrive();
  }

  /* Opacity below 1 on a preserve-3d element flattens it, so a piece fades
     through its children (faces, edges, panels) and never through itself. */
  function fade(pc, op) {
    var v = op.toFixed(3);
    if (pc.lastOp === v) return;
    pc.lastOp = v;
    if (!pc.kids) pc.kids = Array.prototype.slice.call(pc.el.children);
    pc.el.style.visibility = op < 0.002 ? 'hidden' : '';
    for (var k = 0; k < pc.kids.length; k++) pc.kids[k].style.opacity = v;
  }

  function shadow(pc, height, op) {
    var hgt = Math.min(height, 600);
    pc.sh.style.opacity = (op * clamp(0.6 - hgt / 700, 0.05, 0.6)).toFixed(3);
    pc.sh.style.transform = 'translate3d(' + (6 + hgt * 0.1).toFixed(2) + 'px,' + (10 + hgt * 0.16).toFixed(2) + 'px,1px) scale(' + (1 + hgt * 0.0016).toFixed(4) + ')';
  }

  /* ---------- loop ---------- */
  var running = false;
  function frame(dt) {
    clock += dt;
    while (events.length && events[0].t <= clock) events.shift().fn();
    if (clock >= nextFlight) { nextFlight = clock + FLIGHT_EVERY; startFlight(); }
    render();
  }
  function setRunning(on) {
    if (on === running) return;
    running = on;
    if (on) M.ticker.add(frame); else M.ticker.remove(frame);
  }

  var resizeQueued = false;
  function onResize() {
    if (resizeQueued) return;
    resizeQueued = true;
    window.requestAnimationFrame(function () { resizeQueued = false; measure(); render(); });
  }
  window.addEventListener('resize', onResize);
  if (app) app.addEventListener('demo:layout', function () { if (morph) onResize(); });
  if (doc.fonts && doc.fonts.ready) doc.fonts.ready.then(onResize);
  M.onLang(onResize);

  measure();

  if (RM) {
    /* final composed state, no loops */
    while (events.length) events.shift().fn();
    land(note);
    flight.first = false;
    clock = 10;
    render();
    if (window.MarktrDemo) window.MarktrDemo.setRevealed(true);
  } else {
    render();
    M.watch(morph ? track : stage, function (on) { setRunning(on && !doc.hidden); });
    doc.addEventListener('visibilitychange', function () {
      if (doc.hidden) setRunning(false);
      else if (isOnScreen()) setRunning(true);
    });
  }
  function isOnScreen() {
    var r = (morph ? track : stage).getBoundingClientRect();
    return r.bottom > 0 && r.top < window.innerHeight;
  }

  window.MarktrScene = {
    /* where "Try the demo" scrolls to: the point where the board has become the window */
    demoScrollY: function () {
      if (!morph) return null;
      var top = track.getBoundingClientRect().top + window.scrollY;
      var total = track.offsetHeight - sticky.offsetHeight;
      return top + total * 0.96;
    }
  };
})();
