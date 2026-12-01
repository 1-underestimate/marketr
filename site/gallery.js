/* gallery.js: "made with this app". One large frame and a row of tabs; each
   tab shows one piece of work. The work is whatever lies in assets/gallery/:
   <key>.mp4 (played muted, in a loop) or <key>.png / .webp / .jpg. A tab with
   no file shows an empty frame that says which file it waits for, so nothing
   is ever shown here that was not made with the app. */
(function () {
  'use strict';
  var S = window.Site;
  var tabs = S.qs('#gTabs'), frame = S.qs('#gFrame'), cap = S.qs('#gCap');
  if (!tabs || !frame) return;
  var video = S.qs('video', frame), img = S.qs('img', frame), empty = S.qs('.g-empty', frame);
  var current = 0, found = {};        /* key -> { type, src } once a file has answered */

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
  function show(n) {
    var list = items(), it = list[n];
    if (!it) return;
    current = n;
    S.qsa('button', tabs).forEach(function (b, i) { b.setAttribute('aria-selected', String(i === n)); });
    cap.textContent = it.cap || '';
    frame.classList.remove('in');
    probe(it.key, function (file) {
      if (current !== n) return;
      video.pause();
      video.hidden = img.hidden = empty.hidden = true;
      if (file && file.type === 'video') { video.src = file.src; video.hidden = false; var p = video.play(); if (p && p.catch) p.catch(function () {}); }
      else if (file) { img.src = file.src; img.hidden = false; }
      else {
        empty.hidden = false;
        S.qs('b', empty).textContent = (S.t('gallery') || {}).empty || '';
        S.qs('span', empty).textContent = 'site/assets/gallery/' + it.key + '.mp4';
      }
      window.requestAnimationFrame(function () { frame.classList.add('in'); });
    });
  }
  function draw() {
    tabs.innerHTML = '';
    items().forEach(function (it, i) {
      var b = document.createElement('button');
      b.type = 'button'; b.setAttribute('role', 'tab'); b.textContent = it.tab;
      b.addEventListener('click', function () { show(i); });
      tabs.appendChild(b);
    });
    show(Math.min(current, Math.max(0, items().length - 1)));
  }
  S.onLang(draw);
  draw();
})();
