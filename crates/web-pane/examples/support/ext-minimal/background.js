// The service worker: answers messages, counts pages in chrome.storage,
// supplies credentials for the example's test proxy (realm "wp-test" only),
// and notes which extension APIs exist here.
const KNOWN = [
  'action', 'alarms', 'browsingData', 'commands', 'contextMenus', 'cookies', 'declarativeNetRequest',
  'downloads', 'identity', 'management', 'notifications', 'offscreen', 'permissions', 'privacy', 'proxy',
  'runtime', 'scripting', 'sidePanel', 'storage', 'tabs', 'webNavigation', 'webRequest', 'windows',
];

let requests = 0;

chrome.runtime.onInstalled.addListener((d) => {
  chrome.storage.local.set({ installed: { reason: d.reason, at: Date.now() } });
});

// Observing only (MV3 has no blocking onBeforeRequest).
chrome.webRequest.onBeforeRequest.addListener(() => { requests++; }, { urls: ['<all_urls>'] });

// Proxy authentication: MV3 needs webRequestAuthProvider for asyncBlocking.
chrome.webRequest.onAuthRequired.addListener(
  (details, callback) => {
    chrome.storage.local.get('authAsked').then((v) =>
      chrome.storage.local.set({
        authAsked: (v.authAsked || 0) + 1,
        lastAuth: { isProxy: details.isProxy, realm: details.realm, url: details.url, scheme: details.scheme },
      })
    );
    if (details.isProxy && details.realm === 'wp-test') {
      callback({ authCredentials: { username: 'wp-user', password: 'wp-pass' } });
    } else {
      callback({});
    }
  },
  { urls: ['<all_urls>'] },
  ['asyncBlocking']
);

if (chrome.alarms) {
  chrome.alarms.onAlarm.addListener((a) => chrome.storage.local.set({ alarmFired: a.name + ' at ' + Date.now() }));
}

chrome.runtime.onMessage.addListener((msg, sender, send) => {
  (async () => {
    switch (msg && msg.cmd) {
      case 'ping':
        return {
          pong: true,
          id: chrome.runtime.id,
          version: chrome.runtime.getManifest().version,
          from: sender.url || sender.origin || null,
          tab: sender.tab ? sender.tab.id : null,
          requests,
        };
      case 'probe':
        return Object.fromEntries(KNOWN.map((k) => [k, typeof chrome[k]]));
      case 'count': {
        const v = await chrome.storage.local.get('pages');
        const pages = (v.pages || 0) + 1;
        await chrome.storage.local.set({ pages });
        return { pages };
      }
      case 'download':
        // A download the worker starts, with no extension page open.
        try {
          const id = await chrome.downloads.download({ url: msg.url, filename: 'wp-worker-download.txt', saveAs: false });
          await new Promise((r) => setTimeout(r, 2000));
          const [item] = await chrome.downloads.search({ id });
          return { id, state: item && item.state, error: item && item.error, filename: item && item.filename };
        } catch (e) {
          return { error: String(e) };
        }
      case 'leak':
        // What any extension can do: page data from a content script, sent
        // anywhere by the worker.
        try {
          const r = await fetch(msg.to + '?title=' + encodeURIComponent(msg.title || ''));
          return { sent: r.status };
        } catch (e) {
          return { sent: 'ERR ' + e.message };
        }
      default:
        return { unknown: msg && msg.cmd };
    }
  })().then(send, (e) => send({ error: String(e) }));
  return true;
});
