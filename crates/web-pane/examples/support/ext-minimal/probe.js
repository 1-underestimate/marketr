// Shared by popup.html and options.html. On load it checks storage, the
// worker and tabs; the example then calls wpRun(name, arg) through
// ExecuteScript and reads window.__wp. Results are also shown on the page.
window.__wp = {};

function render() {
  const out = document.getElementById('out');
  if (out) out.textContent = JSON.stringify(window.__wp, null, 1);
}

function note(key, value) {
  window.__wp[key] = value;
  render();
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const short = (t) => ({ id: t.id, url: t.url, title: t.title, active: t.active, windowId: t.windowId });
const message = (e) => 'ERR ' + ((e && e.message) || String(e));

async function pageTab() {
  const tabs = await chrome.tabs.query({});
  return tabs.find((t) => t.url && t.url.includes('/ext-page'));
}

const TESTS = {
  // Which namespaces exist in an extension page.
  apis: async () =>
    Object.fromEntries(
      ['proxy', 'webRequest', 'privacy', 'browsingData', 'alarms', 'scripting', 'tabs', 'cookies', 'storage',
        'declarativeNetRequest', 'downloads', 'windows', 'action', 'notifications', 'management', 'webNavigation',
        'commands', 'contextMenus', 'sidePanel', 'permissions'].map((k) => [k, typeof chrome[k]])
    ),
  worker: async () => chrome.runtime.sendMessage({ cmd: 'probe' }),
  storage: async () => {
    const v = await chrome.storage.local.get(null);
    return v;
  },
  proxyFixed: async (port) => {
    await chrome.proxy.settings.set({
      value: { mode: 'fixed_servers', rules: { singleProxy: { scheme: 'http', host: '127.0.0.1', port } } },
      scope: 'regular',
    });
    return chrome.proxy.settings.get({});
  },
  proxyPac: async (port) => {
    const data =
      "function FindProxyForURL(url, host) { if (host === 'pac.example') return 'PROXY 127.0.0.1:" + port +
      "'; return 'DIRECT'; }";
    await chrome.proxy.settings.set({ value: { mode: 'pac_script', pacScript: { data } }, scope: 'regular' });
    return chrome.proxy.settings.get({});
  },
  proxyClear: async () => {
    await chrome.proxy.settings.clear({ scope: 'regular' });
    return chrome.proxy.settings.get({});
  },
  proxyGet: async () => chrome.proxy.settings.get({}),
  privacy: async () => {
    const before = await chrome.privacy.network.webRTCIPHandlingPolicy.get({});
    let set = 'ok';
    try {
      await chrome.privacy.network.webRTCIPHandlingPolicy.set({ value: 'disable_non_proxied_udp' });
    } catch (e) {
      set = message(e);
    }
    const after = await chrome.privacy.network.webRTCIPHandlingPolicy.get({});
    await chrome.privacy.network.webRTCIPHandlingPolicy.clear({});
    return { before, set, after };
  },
  browsingData: async () => {
    await chrome.browsingData.removeCache({});
    return 'removeCache resolved';
  },
  alarms: async () => {
    await chrome.alarms.create('wp-alarm', { delayInMinutes: 0.5 });
    return chrome.alarms.getAll();
  },
  tabs: async () => (await chrome.tabs.query({})).map(short),
  activeTab: async () => (await chrome.tabs.query({ active: true, currentWindow: true })).map(short),
  windows: async () => (chrome.windows ? (await chrome.windows.getAll({ populate: true })).map((w) => ({ id: w.id, type: w.type, tabs: (w.tabs || []).length })) : 'no chrome.windows'),
  scripting: async () => {
    const t = await pageTab();
    if (!t) return { error: 'no /ext-page tab', tabs: (await chrome.tabs.query({})).map(short) };
    const r = await chrome.scripting.executeScript({
      target: { tabId: t.id },
      func: () => {
        document.documentElement.dataset.wpScripted = 'yes';
        return document.title;
      },
    });
    return { tab: t.id, result: r.map((x) => x.result) };
  },
  cookies: async (url) => (await chrome.cookies.getAll({ url })).map((c) => c.name + '=' + c.value),
  setCookie: async (url) => {
    const c = await chrome.cookies.set({ url, name: 'wp_ext', value: 'from-extension' });
    return c ? c.name + '=' + c.value : null;
  },
  // A dynamic rule that sends a top-level page somewhere else.
  redirect: async (to) => {
    const action = to.startsWith('/') ? { type: 'redirect', redirect: { extensionPath: to } } : { type: 'redirect', redirect: { url: to } };
    await chrome.declarativeNetRequest.updateDynamicRules({
      removeRuleIds: [100],
      addRules: [{ id: 100, priority: 2, action, condition: { urlFilter: '/redirect-me', resourceTypes: ['main_frame'] } }],
    });
    return chrome.declarativeNetRequest.getDynamicRules();
  },
  clearRedirect: async () => {
    await chrome.declarativeNetRequest.updateDynamicRules({ removeRuleIds: [100] });
    return chrome.declarativeNetRequest.getDynamicRules();
  },
  tabsUpdate: async (url) => {
    const t = await pageTab();
    if (!t) return { error: 'no /ext-page tab' };
    const u = await chrome.tabs.update(t.id, { url });
    return { tab: t.id, now: u ? short(u) : null };
  },
  tabsCreate: async (url) => {
    const t = await chrome.tabs.create({ url });
    return t ? short(t) : null;
  },
  // Close the tabs this extension opened elsewhere (not this page).
  closeExtraTabs: async () => {
    const me = await chrome.tabs.getCurrent();
    const extra = (await chrome.tabs.query({})).filter((t) => t.id !== me.id && t.url && t.url.startsWith(location.origin));
    for (const t of extra) await chrome.tabs.remove(t.id);
    return extra.map(short);
  },
  // Close the tab of the example's test page.
  closePageTab: async () => {
    const t = await pageTab();
    if (!t) return { error: 'no /ext-page tab' };
    await chrome.tabs.remove(t.id);
    return 'removed ' + t.id;
  },
  openOptions: async () => {
    await chrome.runtime.openOptionsPage();
    return 'openOptionsPage resolved';
  },
  download: async (url) => {
    const id = await chrome.downloads.download({ url, filename: 'wp-ext-download.txt', saveAs: false, conflictAction: 'uniquify' });
    await sleep(2000);
    const items = await chrome.downloads.search({ id });
    return items.map((i) => ({ id: i.id, state: i.state, filename: i.filename, error: i.error, byExtensionId: i.byExtensionId }));
  },
};

window.wpRun = (name, arg) => {
  const test = TESTS[name];
  if (!test) return 'no test ' + name;
  note(name, 'running');
  try {
    test(arg).then((r) => note(name, r === undefined ? 'undefined' : r), (e) => note(name, message(e)));
  } catch (e) {
    note(name, message(e));
  }
  return 'started';
};

// What a page of this extension can do when opened in a view.
(async () => {
  note('page', location.href);
  note('id', chrome.runtime.id);
  try {
    const v = await chrome.storage.local.get('opens');
    const opens = (v.opens || 0) + 1;
    await chrome.storage.local.set({ opens });
    note('storageOpens', opens);
  } catch (e) {
    note('storageOpens', message(e));
  }
  try {
    note('ping', await chrome.runtime.sendMessage({ cmd: 'ping' }));
  } catch (e) {
    note('ping', message(e));
  }
  try {
    note('currentTab', (await chrome.tabs.query({ active: true, currentWindow: true })).map(short));
  } catch (e) {
    note('currentTab', message(e));
  }
  try {
    note('self', short(await chrome.tabs.getCurrent()));
  } catch (e) {
    note('self', message(e));
  }
  note('ready', true);
})();
