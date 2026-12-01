/* core.js: what the window and the journey share: one animation loop, a
   spring, the page's language and theme. The loop and the spring are kept
   from the first version of the site (they were the sound part of it).
   Exposes window.Site. Plain script, no modules. */
(function () {
  'use strict';
  var root = document.documentElement;
  var BRAND = window.BRAND || { name: 'Marktr' };
  var I18N = window.I18N || {};

  function qs(sel, ctx) { return (ctx || document).querySelector(sel); }
  function qsa(sel, ctx) { return Array.prototype.slice.call((ctx || document).querySelectorAll(sel)); }
  function clamp(x, a, b) { return x < a ? a : x > b ? b : x; }
  function lerp(a, b, t) { return a + (b - a) * t; }
  function smooth(a, b, x) { var t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); }
  function store(key, value) {
    try {
      if (value === undefined) return window.localStorage.getItem(key);
      window.localStorage.setItem(key, value);
    } catch (e) { /* no storage: the choice lasts for this visit */ }
    return null;
  }

  var mq = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
  var reduced = !!(mq && mq.matches);

  /* ---------- one requestAnimationFrame loop for everything ---------- */
  var springs = [], frames = [], rafId = 0, last = 0;
  function loop(now) {
    rafId = 0;
    var dt = last ? Math.min((now - last) / 1000, 1 / 20) : 1 / 60;
    last = now;
    for (var i = springs.length - 1; i >= 0; i--) {
      var s = springs[i];
      if (!s.step(dt)) { springs.splice(i, 1); s.active = false; s.rest(); }
    }
    var list = frames.slice();
    for (var j = 0; j < list.length; j++) {
      try { list[j](dt, now); } catch (err) { if (window.console) console.error(err); }
    }
    if (springs.length || frames.length) rafId = window.requestAnimationFrame(loop);
    else last = 0;
  }
  function wake() { if (!rafId) rafId = window.requestAnimationFrame(loop); }
  var ticker = {
    add: function (fn) { if (typeof fn === 'function' && frames.indexOf(fn) < 0) frames.push(fn); wake(); },
    remove: function (fn) { var i = frames.indexOf(fn); if (i >= 0) frames.splice(i, 1); }
  };

  /* ---------- a spring: damped oscillator, fixed 1/240 s steps ----------
     new Spring(0, { stiffness, damping, onUpdate }).set(target) */
  var STEP = 1 / 240;
  function Spring(value, o) {
    o = o || {};
    this.x = value || 0; this.v = 0; this.target = this.x;
    this.k = o.stiffness || 170; this.c = o.damping == null ? 26 : o.damping;
    this.precision = o.precision || 0.001;
    this.onUpdate = o.onUpdate || null; this.onRest = o.onRest || null;
    this.active = false; this.acc = 0;
  }
  Spring.prototype.set = function (target) {
    this.target = target;
    if (reduced) return this.jump(target);
    if (!this.active) { this.active = true; this.acc = 0; springs.push(this); wake(); }
    return this;
  };
  Spring.prototype.jump = function (value) {
    this.x = this.target = value; this.v = 0;
    if (this.active) { var i = springs.indexOf(this); if (i >= 0) springs.splice(i, 1); this.active = false; }
    if (this.onUpdate) this.onUpdate(value);
    return this;
  };
  Spring.prototype.step = function (dt) {
    this.acc += dt;
    while (this.acc >= STEP) {
      this.v += (-this.k * (this.x - this.target) - this.c * this.v) * STEP;
      this.x += this.v * STEP;
      this.acc -= STEP;
    }
    var moving = Math.abs(this.x - this.target) > this.precision || Math.abs(this.v) > this.precision * 10;
    if (moving && this.onUpdate) this.onUpdate(this.x);
    return moving;
  };
  Spring.prototype.rest = function () {
    this.x = this.target; this.v = 0;
    if (this.onUpdate) this.onUpdate(this.x);
    if (this.onRest) this.onRest(this.x);
  };

  /* ---------- language ---------- */
  var lang = root.getAttribute('lang') === 'en' ? 'en' : 'ja';
  var langListeners = [];
  function t(path) {
    var parts = path.split('.'), o = I18N[lang];
    for (var i = 0; i < parts.length && o != null; i++) o = o[parts[i]];
    return typeof o === 'string' ? o.replace(/\{name\}/g, BRAND.name) : o;
  }
  function applyLang() {
    root.setAttribute('lang', lang);
    qsa('[data-i18n]').forEach(function (el) { el.textContent = t(el.getAttribute('data-i18n')) || ''; });
    qsa('[data-lang]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-lang') === lang)); });
    qsa('[data-brand="name"]').forEach(function (el) { el.textContent = BRAND.name; });
    document.title = t('title') || BRAND.name;
    var meta = qs('meta[name="description"]');
    if (meta) meta.setAttribute('content', t('descriptor') || '');
    langListeners.forEach(function (fn) { fn(lang); });
  }
  qsa('[data-lang]').forEach(function (b) {
    b.addEventListener('click', function () {
      lang = b.getAttribute('data-lang') === 'en' ? 'en' : 'ja';
      store('site-lang', lang);
      applyLang();
    });
  });

  /* ---------- theme (the window's View menu switches it, as in the app) ---------- */
  var themeListeners = [];
  function theme() { return root.getAttribute('data-theme') === 'dark' ? 'dark' : 'light'; }
  function setTheme(name, remember) {
    root.setAttribute('data-theme', name === 'dark' ? 'dark' : 'light');
    if (remember !== false) store('site-theme', theme());
    themeListeners.forEach(function (fn) { fn(theme()); });
  }

  window.Site = {
    qs: qs, qsa: qsa, clamp: clamp, lerp: lerp, smooth: smooth,
    reduced: reduced, ticker: ticker, Spring: Spring, brand: BRAND,
    t: t, lang: function () { return lang; }, applyLang: applyLang,
    onLang: function (fn) { langListeners.push(fn); },
    theme: theme, setTheme: setTheme, onTheme: function (fn) { themeListeners.push(fn); }
  };
})();
