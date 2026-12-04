// Starts the buttons on a page of a site that has an adapter, in the top
// page only. Posts are found once when the document is ready, then only
// where the page changes: a post that is added, or one whose insides
// change (the site drew its row of actions again). No work is done for the
// whole page on a change, and a post that has left the page costs nothing.

const SITE = SITES.find((site) => site.hosts.includes(location.hostname));

if (SITE && window.top === window) {
  Object.defineProperty(globalThis, ANSWER, { value: answer, configurable: false, writable: false });

  // The button of each post element; gone with the element.
  const buttons = new WeakMap();

  // The colour of the row's own icons, for the button.
  const rowColour = (bar) => {
    const icon = bar.querySelector('svg');
    if (!icon) return '';
    try {
      return window.getComputedStyle(icon).color || '';
    } catch (e) {
      return '';
    }
  };

  const attach = (post) => {
    const bar = SITE.bar(post);
    if (!bar) return;
    let item = buttons.get(post);
    if (!item) {
      item = makeButton(SITE, rowColour(bar));
      if (!item) return;
      item.post = post;
      buttons.set(post, item);
    }
    // The site may put another post into the same element: the button
    // follows the post it shows now.
    const status = SITE.status(post);
    if (status !== item.status) {
      item.status = status;
      if (item.state !== 'pending') {
        show(item, remembered.has(`${SITE.id}:${status}`) ? 'clipped' : 'idle');
      }
    }
    if (item.host.parentNode !== bar || item.host !== bar.lastElementChild) {
      bar.appendChild(item.host);
    }
  };

  const ours = (node) => node.nodeType === 1 && node.localName === TAG;

  const posts = (node, found) => {
    if (node.nodeType !== 1 || ours(node)) return;
    const around = node.closest(SITE.post);
    if (around) found.add(around);
    if (node.firstElementChild) {
      for (const post of node.querySelectorAll(SITE.post)) found.add(post);
    }
  };

  const changed = (records) => {
    const found = new Set();
    for (const record of records) {
      for (const node of record.addedNodes) posts(node, found);
      // A row of actions that lost our button is drawn again.
      for (const node of record.removedNodes) {
        if (ours(node) && record.target.nodeType === 1) {
          const around = record.target.closest(SITE.post);
          if (around) found.add(around);
        }
      }
    }
    for (const post of found) {
      try {
        attach(post);
      } catch (e) {}
    }
  };

  const begin = () => {
    for (const post of document.querySelectorAll(SITE.post)) {
      try {
        attach(post);
      } catch (e) {}
    }
    new MutationObserver(changed).observe(document.documentElement, { childList: true, subtree: true });
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', begin, { once: true });
  } else {
    begin();
  }
}
