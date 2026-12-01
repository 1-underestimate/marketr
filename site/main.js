/* main.js: shared motion (ticker and spring), language, theme, scroll reveals,
   the looping tiles, the showcase and the media probes.
   Exposes window.Marktr for demo.js and scene.js. Plain script, no modules. */
(function () {
  'use strict';

  var doc = document;
  var root = doc.documentElement;
  var BRAND = window.BRAND || { name: 'Marktr', tagline: {} };
  var I18N = window.I18N || {};

  function qs(sel, ctx) { return (ctx || doc).querySelector(sel); }
  function qsa(sel, ctx) { return Array.prototype.slice.call((ctx || doc).querySelectorAll(sel)); }
  function clamp(x, a, b) { return x < a ? a : x > b ? b : x; }
  function lerp(a, b, t) { return a + (b - a) * t; }
  /* smoothstep between edges a and b */
  function smooth(a, b, x) { var t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); }

  function store(key, value) {
    try {
      if (value === undefined) return window.localStorage.getItem(key);
      window.localStorage.setItem(key, value);
    } catch (e) { /* private mode or file:// without storage */ }
    return null;
  }

  /* ---------- reduced motion ---------- */
  var mqReduced = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
  var reduced = !!(mqReduced && mqReduced.matches);
  root.classList.toggle('rm', reduced);
  function isReduced() { return reduced; }

  /* ---------- ticker: one requestAnimationFrame loop for everything ---------- */
  var springs = [];
  var frames = [];
  var rafId = 0;
  var lastTime = 0;

  function loop(now) {
    rafId = 0;
    var dt = lastTime ? Math.min((now - lastTime) / 1000, 1 / 20) : 1 / 60;
    lastTime = now;
    var i;
    for (i = springs.length - 1; i >= 0; i--) {
      var s = springs[i];
      if (!s.step(dt)) {
        springs.splice(i, 1);
        s.active = false;
        s.rest();
      }
    }
    var list = frames.slice();
    for (i = 0; i < list.length; i++) {
      try { list[i](dt, now); } catch (err) { if (window.console) console.error(err); }
    }
    if (springs.length || frames.length) rafId = window.requestAnimationFrame(loop);
    else lastTime = 0;
  }
  function wake() { if (!rafId) rafId = window.requestAnimationFrame(loop); }

  var ticker = {
    add: function (fn) { if (frames.indexOf(fn) < 0) frames.push(fn); wake(); },
    remove: function (fn) { var i = frames.indexOf(fn); if (i >= 0) frames.splice(i, 1); },
    has: function (fn) { return frames.indexOf(fn) >= 0; }
  };

  /* ---------- the spring integrator ----------
     Damped harmonic oscillator, fixed 1/240 s substeps (semi-implicit Euler).
     stiffness k, damping c, mass m. Lower damping means more overshoot.
     new Spring(0, { stiffness: 170, damping: 26, mass: 1, precision: 0.001, onUpdate: fn })
     spring.set(target[, velocity])  spring.jump(value)  spring.settled() -> Promise */
  var STEP = 1 / 240;

  function Spring(value, opts) {
    opts = opts || {};
    this.x = value || 0;
    this.v = 0;
    this.target = this.x;
    this.k = opts.stiffness || 170;
    this.c = opts.damping == null ? 26 : opts.damping;
    this.m = opts.mass || 1;
    this.precision = opts.precision || 0.001;
    this.onUpdate = opts.onUpdate || null;
    this.onRest = opts.onRest || null;
    this.active = false;
    this.acc = 0;
    this.waiters = [];
  }
  Spring.prototype.config = function (opts) {
    if (opts.stiffness) this.k = opts.stiffness;
    if (opts.damping != null) this.c = opts.damping;
    if (opts.mass) this.m = opts.mass;
    return this;
  };
  Spring.prototype.set = function (target, velocity) {
    this.target = target;
    if (velocity !== undefined) this.v = velocity;
    if (reduced) return this.jump(target);
    if (!this.active) {
      this.active = true;
      this.acc = 0;
      springs.push(this);
      wake();
    }
    return this;
  };
  Spring.prototype.jump = function (value) {
    this.x = this.target = value;
    this.v = 0;
    if (this.active) {
      var i = springs.indexOf(this);
      if (i >= 0) springs.splice(i, 1);
      this.active = false;
    }
    if (this.onUpdate) this.onUpdate(value);
    this.flush();
    return this;
  };
  Spring.prototype.step = function (dt) {
    this.acc += dt;
    while (this.acc >= STEP) {
      var a = (-this.k * (this.x - this.target) - this.c * this.v) / this.m;
      this.v += a * STEP;
      this.x += this.v * STEP;
      this.acc -= STEP;
    }
    var p = this.precision;
    var moving = Math.abs(this.x - this.target) > p || Math.abs(this.v) > p * 10;
    if (moving && this.onUpdate) this.onUpdate(this.x);
    return moving;
  };
  Spring.prototype.rest = function () {
    this.x = this.target;
    this.v = 0;
    if (this.onUpdate) this.onUpdate(this.x);
    if (this.onRest) this.onRest(this.x);
    this.flush();
  };
  Spring.prototype.flush = function () {
    var w = this.waiters;
    this.waiters = [];
    for (var i = 0; i < w.length; i++) w[i]();
  };
  Spring.prototype.settled = function () {
    var self = this;
    return new Promise(function (resolve) {
      if (!self.active) resolve();
      else self.waiters.push(resolve);
    });
  };

  /* Presets used across the page. Tune here. */
  var SPRINGS = {
    land:   { stiffness: 220, damping: 17 },   /* pieces landing: a visible overshoot */
    drop:   { stiffness: 260, damping: 11 },   /* the cube: falls and bounces */
    flight: { stiffness: 70,  damping: 15 },   /* clip card flight progress 0..1 */
    pane:   { stiffness: 260, damping: 26 },   /* demo panes making room */
    pop:    { stiffness: 340, damping: 18 },   /* small pops: nodes, badges */
    camera: { stiffness: 40,  damping: 13 },   /* pointer camera */
    cursor: { stiffness: 90,  damping: 18 },   /* the demo's drawn cursor */
    tilt:   { stiffness: 120, damping: 11 }    /* showcase frames */
  };

  /* ---------- language ---------- */
  var lang = root.getAttribute('lang') === 'en' ? 'en' : 'ja';
  var langListeners = [];

  function lookup(path, l) {
    var o = I18N[l];
    var parts = path.split('.');
    for (var i = 0; i < parts.length && o != null; i++) o = o[parts[i]];
    return o;
  }
  function fillName(s) { return typeof s === 'string' ? s.replace(/\{name\}/g, BRAND.name) : s; }
  function t(path, vars) {
    var s = lookup(path, lang);
    if (s == null) s = lookup(path, 'ja');
    if (s == null) return '';
    if (typeof s !== 'string') return s;
    s = fillName(s);
    if (vars) for (var k in vars) if (Object.prototype.hasOwnProperty.call(vars, k)) s = s.split('{' + k + '}').join(vars[k]);
    return s;
  }

  function applyLang() {
    root.setAttribute('lang', lang);
    qsa('[data-i18n]').forEach(function (el) { el.textContent = t(el.getAttribute('data-i18n')); });
    qsa('[data-i18n-html]').forEach(function (el) { el.innerHTML = t(el.getAttribute('data-i18n-html')); });
    qsa('[data-i18n-attr]').forEach(function (el) {
      el.getAttribute('data-i18n-attr').split(';').forEach(function (pair) {
        var bits = pair.split(':');
        if (bits.length === 2) el.setAttribute(bits[0].trim(), t(bits[1].trim()));
      });
    });
    qsa('[data-i18n-list]').forEach(function (el) {
      var items = t(el.getAttribute('data-i18n-list'));
      el.innerHTML = '';
      if (!items || !items.length) return;
      items.forEach(function (text) {
        var li = doc.createElement('li');
        li.textContent = fillName(text);
        el.appendChild(li);
      });
    });
    qsa('[data-brand]').forEach(function (el) {
      var v = BRAND[el.getAttribute('data-brand')];
      if (typeof v === 'string') el.textContent = v;
    });
    doc.title = t('meta.title');
    var meta = qs('meta[name="description"]');
    if (meta) meta.setAttribute('content', t('meta.description'));
    qsa('[data-lang]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-lang') === lang)); });
    langListeners.forEach(function (fn) { try { fn(lang); } catch (e) { if (window.console) console.error(e); } });
  }
  function setLang(l) {
    if (l !== 'ja' && l !== 'en') return;
    lang = l;
    store('site-lang', l);
    applyLang();
  }
  qsa('[data-lang]').forEach(function (b) {
    b.addEventListener('click', function () { setLang(b.getAttribute('data-lang')); });
  });

  /* ---------- theme ---------- */
  var themeListeners = [];
  function theme() { return root.getAttribute('data-theme') === 'dark' ? 'dark' : 'light'; }
  function setTheme(th) {
    root.setAttribute('data-theme', th);
    store('site-theme', th);
    var btn = qs('#themeBtn');
    if (btn) btn.setAttribute('aria-pressed', String(th === 'dark'));
    themeListeners.forEach(function (fn) { try { fn(th); } catch (e) { if (window.console) console.error(e); } });
  }
  var themeBtn = qs('#themeBtn');
  if (themeBtn) {
    themeBtn.setAttribute('aria-pressed', String(theme() === 'dark'));
    themeBtn.addEventListener('click', function () {
      root.classList.add('theme-anim');
      setTheme(theme() === 'dark' ? 'light' : 'dark');
      window.setTimeout(function () { root.classList.remove('theme-anim'); }, 420);
    });
  }

  /* ---------- visibility helper (pause everything off screen) ---------- */
  function watch(el, cb, opts) {
    if (!el) return;
    if (!('IntersectionObserver' in window)) { cb(true, null); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) { cb(en.isIntersecting, en); });
    }, opts || { threshold: 0 });
    io.observe(el);
    return io;
  }

  /* ---------- nav: hairline once scrolled, current section ---------- */
  var nav = qs('#nav');
  function onScrollNav() { if (nav) nav.classList.toggle('scrolled', window.scrollY > 8); }
  window.addEventListener('scroll', onScrollNav, { passive: true });
  onScrollNav();

  var navLinks = qsa('.nav-links a');
  function markCurrent(id) {
    navLinks.forEach(function (a) {
      if (a.getAttribute('href') === '#' + id) a.setAttribute('aria-current', 'true');
      else a.removeAttribute('aria-current');
    });
  }
  ['features', 'principles', 'showcase', 'roadmap'].forEach(function (id) {
    watch(doc.getElementById(id), function (on) { if (on) markCurrent(id); }, { rootMargin: '-45% 0px -50% 0px' });
  });

  /* ---------- in-page links ---------- */
  doc.addEventListener('click', function (e) {
    var a = e.target && e.target.closest ? e.target.closest('a[href^="#"]') : null;
    if (!a) return;
    var id = a.getAttribute('href').slice(1);
    var behavior = reduced ? 'auto' : 'smooth';
    if (id === 'top') {
      e.preventDefault();
      window.scrollTo({ top: 0, behavior: behavior });
      return;
    }
    if (id === 'demo' && window.MarktrScene && typeof window.MarktrScene.demoScrollY === 'function') {
      var y = window.MarktrScene.demoScrollY();
      if (y != null) {
        e.preventDefault();
        window.scrollTo({ top: y, behavior: behavior });
        if (id === 'demo') markCurrent('demo');
      }
    }
  });

  /* ---------- scroll reveals ---------- */
  function setupReveals() {
    var els = qsa('[data-reveal]');
    /* stagger siblings that reveal together: 70 ms apart */
    els.forEach(function (el) {
      var sibs = qsa(':scope > [data-reveal]', el.parentNode);
      var idx = Math.min(sibs.indexOf(el), 5);
      el.style.setProperty('--d', (idx * 70) + 'ms');
    });
    if (reduced || !('IntersectionObserver' in window)) {
      els.forEach(function (el) { el.classList.add('in'); });
      return;
    }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (en.isIntersecting) { en.target.classList.add('in'); io.unobserve(en.target); }
      });
    }, { threshold: 0.12, rootMargin: '0px 0px -6% 0px' });
    els.forEach(function (el) { io.observe(el); });
  }

  /* ---------- looping tiles ---------- */
  function typer(el) {
    var full = el.getAttribute('data-type') || '';
    var tile = el.closest('.tile');
    var timer = 0;
    var live = false;
    function stop() { live = false; window.clearTimeout(timer); el.textContent = full; if (tile) tile.classList.add('typed'); }
    function run() {
      var i = 0;
      el.textContent = '';
      if (tile) tile.classList.remove('typed');
      (function next() {
        if (!live) return;
        if (i <= full.length) {
          el.textContent = full.slice(0, i++);
          timer = window.setTimeout(next, i < 2 ? 380 : 42 + Math.random() * 40);
        } else {
          if (tile) tile.classList.add('typed');
          timer = window.setTimeout(function () { if (live) run(); }, 3800);
        }
      })();
    }
    return {
      start: function () { if (reduced) { stop(); return; } if (live) return; live = true; run(); },
      stop: stop
    };
  }

  function counter(el) {
    var to = parseFloat(el.getAttribute('data-count')) || 0;
    var t0 = 0;
    var live = false;
    var DUR = 1.6;      /* seconds to tick up */
    var HOLD = 5.5;     /* seconds before it ticks again */
    function frame(dt, now) {
      if (!t0) t0 = now;
      var p = (now - t0) / 1000;
      var k = clamp(p / DUR, 0, 1);
      var eased = 1 - Math.pow(1 - k, 4);
      el.textContent = String(Math.round(to * eased));
      if (p > DUR + HOLD) t0 = now;
    }
    return {
      start: function () { if (reduced) { el.textContent = String(to); return; } if (live) return; live = true; t0 = 0; ticker.add(frame); },
      stop: function () { live = false; ticker.remove(frame); el.textContent = String(to); }
    };
  }

  function setupTiles() {
    qsa('[data-live]').forEach(function (tile) {
      var parts = [];
      qsa('[data-type]', tile).forEach(function (el) { parts.push(typer(el)); });
      qsa('[data-count]', tile).forEach(function (el) { parts.push(counter(el)); });
      if (reduced) { parts.forEach(function (p) { p.stop(); }); return; }
      watch(tile, function (on) {
        tile.classList.toggle('is-live', on);
        parts.forEach(function (p) { if (on) p.start(); else p.stop(); });
      }, { threshold: 0.3 });
    });
  }

  /* ---------- showcase: theme switch and scroll tilt ---------- */
  function setupShowcase() {
    var screen = qs('#shotScreen');
    var buttons = qsa('[data-shot]').filter(function (b) { return b.tagName === 'BUTTON'; });
    var chosen = false;
    function show(which) {
      if (screen) screen.setAttribute('data-shot', which);
      buttons.forEach(function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-shot') === which)); });
    }
    buttons.forEach(function (b) {
      b.addEventListener('click', function () { chosen = true; show(b.getAttribute('data-shot')); });
    });
    show(theme());
    themeListeners.push(function (th) { if (!chosen) show(th); });

    /* Frames tilt with scroll speed and settle (spring) when scrolling stops. */
    var frames3d = qsa('[data-tilt]');
    if (reduced || !frames3d.length) return;
    var springsT = frames3d.map(function (el, i) {
      return new Spring(0, {
        stiffness: SPRINGS.tilt.stiffness, damping: SPRINGS.tilt.damping, precision: 0.01,
        onUpdate: function (x) {
          var ry = i === 0 ? x * -0.35 : x * 0.5;
          el.style.transform = 'rotateX(' + x.toFixed(3) + 'deg) rotateY(' + ry.toFixed(3) + 'deg)';
        }
      });
    });
    var lastY = window.scrollY;
    var lastT = 0;
    var push = 0;
    var on = false;
    function frame() {
      push *= 0.86;
      springsT.forEach(function (s) { s.set(push); });
      if (Math.abs(push) < 0.01) { push = 0; ticker.remove(frame); }
    }
    window.addEventListener('scroll', function () {
      var now = window.performance ? performance.now() : Date.now();
      var dy = window.scrollY - lastY;
      var dtt = Math.max(16, now - lastT);
      lastY = window.scrollY;
      lastT = now;
      if (!on) return;
      var v = dy / dtt; /* px per ms */
      push = clamp(push * 0.5 + v * 4.5, -9, 9);
      ticker.add(frame);
    }, { passive: true });
    watch(qs('#showcase'), function (vis) { on = vis; });
  }

  /* ---------- media probes (no fetch: Image and video elements work on file://) ---------- */
  function setupProbes() {
    var phone = qs('#phoneScreen');
    if (phone) {
      var img = new Image();
      img.onload = function () {
        var shown = doc.createElement('img');
        shown.src = img.src;
        shown.className = 'phone-img';
        shown.setAttribute('alt', t('showcase.phoneAlt'));
        shown.setAttribute('data-i18n-attr', 'alt:showcase.phoneAlt');
        phone.innerHTML = '';
        phone.appendChild(shown);
        phone.classList.add('has-image');
      };
      img.src = 'assets/phone-1.png';
    }
    var film = qs('#filmFrame');
    if (film) {
      var v = doc.createElement('video');
      v.preload = 'metadata';
      v.playsInline = true;
      v.addEventListener('loadedmetadata', function () {
        v.controls = true;
        v.setAttribute('controls', '');
        film.innerHTML = '';
        film.appendChild(v);
        film.classList.add('has-video');
      }, { once: true });
      v.addEventListener('error', function () { /* keep the placeholder */ }, { once: true });
      v.src = 'assets/intro.mp4';
    }
  }

  /* ---------- public API ---------- */
  window.Marktr = {
    Spring: Spring,
    SPRINGS: SPRINGS,
    ticker: ticker,
    isReduced: isReduced,
    clamp: clamp,
    lerp: lerp,
    smooth: smooth,
    store: store,
    watch: watch,
    t: t,
    lang: function () { return lang; },
    onLang: function (fn) { langListeners.push(fn); },
    theme: theme,
    onTheme: function (fn) { themeListeners.push(fn); },
    brand: BRAND
  };

  applyLang();
  setupReveals();
  setupTiles();
  setupShowcase();
  setupProbes();
})();
