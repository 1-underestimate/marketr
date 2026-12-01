/* gallery.js: "made with this app". A row of tall cards, one piece of work
   each, playing muted in a loop while on screen. The work is whatever lies in
   assets/gallery/: <key>.mp4, or <key>.webp / .png / .jpg. A card with no
   file shows an empty frame that names the file it waits for.

   Stand-ins: while the real work does not exist yet, other material may be
   put there to look at the layout. That folder is kept out of Git, and the
   file assets/gallery/placeholder.js (also local only) makes every card say
   so:  window.GALLERY_PLACEHOLDER = 'where the stand-ins come from'; */
(function () {
  'use strict';
  var S = window.Site;
  var grid = S.qs('#gGrid');
  if (!grid) return;
  var found = {};         /* key -> { type, src } once a file has answered, null when none did */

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
        v.onloadedmetadata = function () { found[key] = { type: 'video', src: src }; done(found[key]); };
        v.onerror = next;
        v.src = src;
      } else {
        var i = new Image();
        i.onload = function () { found[key] = { type: 'image', src: src }; done(found[key]); };
        i.onerror = next;
        i.src = src;
      }
    })();
  }
  var io = 'IntersectionObserver' in window ? new IntersectionObserver(function (entries) {
    entries.forEach(function (en) {
      en.target.classList.toggle('in', en.isIntersecting);
      var v = en.target.querySelector('video');
      if (!v) return;
      if (en.isIntersecting && !S.reduced) { var p = v.play(); if (p && p.catch) p.catch(function () {}); } else v.pause();
    });
  }, { threshold: .25 }) : null;

  function draw() {
    var g = S.t('gallery') || {}, stand = window.GALLERY_PLACEHOLDER;
    grid.innerHTML = '';
    items().forEach(function (it, n) {
      var card = document.createElement('figure');
      card.className = 'g-card';
      card.style.transitionDelay = (n * 70) + 'ms';
      card.innerHTML = '<div class="g-media"></div><figcaption><b></b><span></span></figcaption>';
      S.qs('b', card).textContent = it.tab;
      S.qs('span', card).textContent = it.cap;
      var media = S.qs('.g-media', card);
      probe(it.key, function (file) {
        if (file && file.type === 'video') {
          var v = document.createElement('video');
          v.muted = true; v.loop = true; v.playsInline = true; v.preload = 'metadata'; v.src = file.src;
          media.appendChild(v);
        } else if (file) {
          var i = document.createElement('img');
          i.alt = it.tab; i.src = file.src;
          media.appendChild(i);
        } else {
          var e = document.createElement('div');
          e.className = 'g-empty';
          e.innerHTML = '<b></b><span></span>';
          S.qs('b', e).textContent = g.empty || '';
          S.qs('span', e).textContent = 'site/assets/gallery/' + it.key + '.mp4';
          media.appendChild(e);
        }
        if (file && stand) {
          var tag = document.createElement('em');
          tag.className = 'g-stand';
          tag.textContent = (g.standIn || 'stand-in') + ' · ' + stand;
          media.appendChild(tag);
        }
        if (io) io.observe(card); else card.classList.add('in');
      });
      grid.appendChild(card);
    });
  }
  /* The title is wider than the screen: it slides across as the page scrolls past. */
  var title = S.qs('#gTitle'), section = S.qs('#gallery');
  function slide() {
    if (!title || S.reduced) return;
    var r = section.getBoundingClientRect(), h = window.innerHeight;
    var t = S.clamp((h - r.top) / (h + r.height), 0, 1);
    title.style.transform = 'translate3d(' + (S.lerp(8, -46, t)).toFixed(2) + 'vw,0,0)';
  }
  window.addEventListener('scroll', slide, { passive: true });
  window.addEventListener('resize', slide);
  S.onLang(draw);
  draw();
  slide();
})();
