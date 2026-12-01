/* gallery.js: "made with this app". A strip of work that flows in from the
   right and out to the left, without end; it slows to a stop under the
   pointer and runs faster while the page is being scrolled.

   The work is whatever lies in assets/gallery/. Four named pieces carry a
   caption (<key>.mp4, or .webp / .png / .jpg; a missing one shows an empty
   frame that names the file it waits for). Further pieces are listed by
   assets/gallery/placeholder.js, a file that exists only on the machine of
   whoever is trying the layout:
     window.GALLERY_PLACEHOLDER = 'where the stand-ins come from';
     window.GALLERY_EXTRA = [{ file: 'x1.mp4', w: 2560, h: 1440 }, ...];
   That folder is kept out of Git, and every stand-in is labelled as one. */
(function () {
  'use strict';
  var S = window.Site;
  var flow = S.qs('#gFlow'), section = S.qs('#gallery'), title = S.qs('#gTitle');
  if (!flow) return;
  var SPEED = 52;                       /* px per second at rest */
  var GAP = 26;
  var DY = [34, -26, 58, -6, 22, -40, 48, 4], ROT = [-2.2, 1.4, -1, 2.4, -1.6, 1, -2.6, 1.8];
  var found = {}, cards = [], total = 0, offset = 0, speed = SPEED, want = SPEED, lastY = window.scrollY, push = 0, tick = 0;

  function items() { return (S.t('gallery') || {}).items || []; }
  /* Which file exists is found by asking for it (no fetch: the page also runs from a folder). */
  function probe(key, done) {
    if (found[key] !== undefined) { done(found[key]); return; }
    var kinds = ['mp4', 'webp', 'png', 'jpg'], n = 0;
    (function next() {
      if (n >= kinds.length) { found[key] = null; done(null); return; }
      var ext = kinds[n++], src = 'assets/gallery/' + key + '.' + ext;
      if (ext === 'mp4') {
        var v = document.createElement('video');
        v.muted = true; v.preload = 'metadata';
        v.onloadedmetadata = function () { found[key] = { type: 'video', src: src, ratio: v.videoWidth / Math.max(1, v.videoHeight) }; done(found[key]); };
        v.onerror = next;
        v.src = src;
      } else {
        var i = new Image();
        i.onload = function () { found[key] = { type: 'image', src: src, ratio: i.naturalWidth / Math.max(1, i.naturalHeight) }; done(found[key]); };
        i.onerror = next;
        i.src = src;
      }
    })();
  }

  function card(file, tab, cap, key) {
    var g = S.t('gallery') || {}, stand = window.GALLERY_PLACEHOLDER;
    var h = Math.round(Math.min(window.innerHeight * .5, 460)), w = Math.round(h * (file ? S.clamp(file.ratio || .8, .6, 1.9) : .8));
    var el = document.createElement('figure');
    el.className = 'g-card';
    el.style.width = w + 'px';
    el.innerHTML = '<div class="g-media" style="height:' + h + 'px"></div>' + (tab ? '<figcaption><b></b><span></span></figcaption>' : '');
    if (tab) { S.qs('b', el).textContent = tab; S.qs('span', el).textContent = cap || ''; }
    var media = S.qs('.g-media', el), video = null;
    if (file && file.type === 'video') {
      video = document.createElement('video');
      video.muted = true; video.loop = true; video.playsInline = true; video.preload = 'none'; video.src = file.src;
      media.appendChild(video);
    } else if (file) {
      var img = document.createElement('img');
      img.alt = tab || ''; img.src = file.src;
      media.appendChild(img);
    } else {
      var e = document.createElement('div');
      e.className = 'g-empty';
      e.innerHTML = '<b></b><span></span>';
      S.qs('b', e).textContent = g.empty || '';
      S.qs('span', e).textContent = 'site/assets/gallery/' + key + '.mp4';
      media.appendChild(e);
    }
    if (file && stand) {
      var tag = document.createElement('em');
      tag.className = 'g-stand';
      tag.textContent = (g.standIn || 'stand-in') + ' · ' + stand;
      media.appendChild(tag);
    }
    flow.appendChild(el);
    return { el: el, w: w, video: video, at: 0, on: false };
  }
  function build() {
    var list = items(), waiting = list.length, named = [];
    flow.innerHTML = ''; cards = [];
    function finish() {
      list.forEach(function (it, i) { cards.push(card(named[i], it.tab, it.cap, it.key)); });
      (window.GALLERY_EXTRA || []).filter(function (x) { return !(x.w > 2600); }).forEach(function (x, i) {
        var c = card({ type: 'video', src: 'assets/gallery/' + x.file, ratio: (x.w || 4) / (x.h || 5) }, null, null, x.file);
        /* The extra pieces go between the named ones, so the captions are spread along the strip. */
        cards.splice(Math.min(cards.length, 1 + i * 2), 0, c);
      });
      var x = 0;
      cards.forEach(function (c, i) { c.at = x; c.dy = DY[i % DY.length]; c.rot = ROT[i % ROT.length]; x += c.w + GAP; });
      total = x;
      flow.style.height = (Math.min(window.innerHeight * .5, 460) + 190) + 'px';
      place();
    }
    if (!waiting) { finish(); return; }
    list.forEach(function (it, i) { probe(it.key, function (file) { named[i] = file; if (--waiting === 0) finish(); }); });
  }
  /* Every card rides the same belt: its place minus how far the belt has run, wrapped around. */
  function place() {
    var vw = window.innerWidth, widest = 0;
    cards.forEach(function (c) { if (c.w > widest) widest = c.w; });
    var span = Math.max(total, vw + widest + GAP);
    cards.forEach(function (c) {
      var x = (((c.at - offset) % span) + span) % span - widest - GAP;
      c.el.style.transform = 'translate3d(' + x.toFixed(1) + 'px,' + (60 + c.dy) + 'px,0) rotate(' + c.rot + 'deg)';
      var on = x > -c.w && x < vw;
      if (on !== c.on) {
        c.on = on;
        if (c.video) { if (on) { var p = c.video.play(); if (p && p.catch) p.catch(function () {}); } else c.video.pause(); }
      }
    });
  }
  function frame(dt) {
    /* Scrolling the page pushes the belt along; the push dies away by itself. */
    var y = window.scrollY, dy = y - lastY;
    lastY = y;
    push = push * .9 + Math.abs(dy) * 2.2;
    speed += (want - speed) * Math.min(1, dt * 5);
    offset += (speed + push) * dt;
    place();
    if (title && (tick++ % 2 === 0)) {
      var r = section.getBoundingClientRect(), h = window.innerHeight;
      title.style.transform = 'translate3d(' + S.lerp(8, -46, S.clamp((h - r.top) / (h + r.height), 0, 1)).toFixed(2) + 'vw,0,0)';
    }
  }
  flow.addEventListener('pointerenter', function () { want = 0; });
  flow.addEventListener('pointerleave', function () { want = SPEED; });
  if (S.reduced) flow.classList.add('still');
  else if ('IntersectionObserver' in window) {
    new IntersectionObserver(function (entries) {
      if (entries[0].isIntersecting) { lastY = window.scrollY; S.ticker.add(frame); }
      else { S.ticker.remove(frame); cards.forEach(function (c) { if (c.video) c.video.pause(); c.on = false; }); }
    }, { rootMargin: '200px' }).observe(section);
  } else S.ticker.add(frame);
  window.addEventListener('resize', build);
  S.onLang(build);
  build();
})();
