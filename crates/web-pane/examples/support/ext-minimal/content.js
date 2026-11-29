// Marks every http(s) page so a capture shows the content script ran, counts
// pages in chrome.storage through the worker, and bridges page messages to
// the worker (the harness posts {wpExt: {...}} and reads data-wp-ext-reply).
(() => {
  const root = document.documentElement;
  root.dataset.wpExt = 'ran';
  const bar = document.createElement('div');
  bar.id = 'wp-ext-mark';
  bar.textContent = 'web-pane test extension: content script ran on ' + location.host;
  bar.style.cssText =
    'position:fixed;left:0;right:0;bottom:0;z-index:2147483647;background:#ff00aa;color:#fff;' +
    'font:bold 18px system-ui,sans-serif;padding:10px;text-align:center';
  (document.body || root).appendChild(bar);
  chrome.runtime.sendMessage({ cmd: 'count' }).then(
    (r) => {
      root.dataset.wpExtPages = String(r && r.pages);
      bar.textContent += ' (page ' + (r && r.pages) + ' counted in chrome.storage)';
    },
    (e) => { root.dataset.wpExtPages = 'ERR ' + e.message; }
  );
  window.addEventListener('message', (ev) => {
    if (ev.source !== window || !ev.data || !ev.data.wpExt) return;
    chrome.runtime.sendMessage(ev.data.wpExt).then(
      (r) => { root.dataset.wpExtReply = JSON.stringify(r); },
      (e) => { root.dataset.wpExtReply = 'ERR ' + e.message; }
    );
  });
})();
