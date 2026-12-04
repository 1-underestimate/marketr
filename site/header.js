/* header.js: the bar across the top (name, version, Docs, GitHub, language,
   theme, Install) and the Install panel. There is no installer yet, so the
   panel says so and gives what there is: the commands that build the app from
   source, what they need, and the page that explains the rest. The links come
   from brand.js. */
(function () {
  'use strict';
  var S = window.Site, bar = S.qs('#topbar');
  if (!bar) return;
  var B = S.brand, panel = S.qs('#install'), button = S.qs('#tbInstall'), themeButton = S.qs('#tbTheme');
  var docs = S.qs('#tbDocs'), source = S.qs('#tbSource');

  if (B.docs) docs.href = B.docs; else docs.remove();
  if (B.repo) source.href = B.repo; else source.remove();
  S.qs('#tbVer').textContent = B.version + ' · Windows';
  themeButton.innerHTML = S.icon('sun-moon');
  themeButton.addEventListener('click', function () { S.setTheme(S.theme() === 'dark' ? 'light' : 'dark'); });

  /* ---------- the Install panel ---------- */
  var COMMANDS = ['git clone ' + (B.repo || '') + '.git', 'cd marketr', 'cargo run -p app'].join('\n');
  function copy(text, done) {
    function byHand() {
      var area = document.createElement('textarea');
      area.value = text; area.setAttribute('readonly', ''); area.style.cssText = 'position:fixed;left:-99px;top:0;opacity:0';
      document.body.appendChild(area); area.select();
      try { if (document.execCommand('copy')) done(); } catch (e) { /* the text stays selectable in the panel */ }
      area.remove();
    }
    if (navigator.clipboard && window.isSecureContext) navigator.clipboard.writeText(text).then(done, byHand); else byHand();
  }
  function draw() {
    var t = S.t('install') || {};
    panel.innerHTML = '<h2 id="inTitle"></h2><p class="in-note"></p><div class="in-code"><pre></pre><button type="button" class="in-copy"></button></div><ul class="in-needs"></ul><p class="in-foot"><a target="_blank" rel="noopener"></a><span></span></p>';
    S.qs('h2', panel).textContent = S.t('install.title') || '';       /* by its own path, so the name is filled in */
    S.qs('.in-note', panel).textContent = t.note || '';
    S.qs('pre', panel).textContent = COMMANDS;
    var copyButton = S.qs('.in-copy', panel);
    copyButton.textContent = t.copy || 'Copy';
    copyButton.addEventListener('click', function () {
      copy(COMMANDS, function () {
        copyButton.textContent = t.copied || 'Copied';
        window.setTimeout(function () { copyButton.textContent = t.copy || 'Copy'; }, 1600);
      });
    });
    (t.needs || []).forEach(function (need) { var li = document.createElement('li'); li.textContent = need; S.qs('.in-needs', panel).appendChild(li); });
    var more = S.qs('.in-foot a', panel);
    if (B.start) { more.href = B.start; more.textContent = (t.more || '') + ' →'; } else more.remove();
    S.qs('.in-foot span', panel).textContent = B.private ? (t.private || '') : '';
    themeButton.setAttribute('aria-label', (S.t('nav') || {}).theme || 'Theme');
    themeButton.title = themeButton.getAttribute('aria-label');
  }
  var openedAt = 0;
  function open(on) {
    panel.hidden = !on;
    openedAt = window.scrollY;
    button.setAttribute('aria-expanded', String(on));
    if (on) show(true);
  }
  button.addEventListener('click', function (e) { e.stopPropagation(); open(panel.hidden); });
  panel.addEventListener('click', function (e) { e.stopPropagation(); });
  document.addEventListener('click', function () { if (!panel.hidden) open(false); });
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape' && !panel.hidden) { open(false); button.focus(); } });

  /* ---------- the bar steps away on the way down and comes back on the way up ---------- */
  var lastY = window.scrollY;
  function show(on) { bar.classList.toggle('away', !on); }
  window.addEventListener('scroll', function () {
    var y = window.scrollY, dy = y - lastY;
    lastY = y;
    bar.classList.toggle('scrolled', y > 8);
    if (!panel.hidden) { if (Math.abs(y - openedAt) > 160) open(false); else return; }   /* scrolled away from it: the panel closes */
    if (y < 80 || dy < -4) show(true); else if (dy > 4) show(false);
  }, { passive: true });
  bar.addEventListener('focusin', function () { show(true); });

  S.onLang(draw);
  draw();
})();
