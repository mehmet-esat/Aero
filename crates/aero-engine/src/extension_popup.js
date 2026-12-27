// Runs in an extension's popup before its own scripts. PAGE is the address of
// the tab the user was looking at.
(() => {
  if (location.protocol !== 'chrome-extension:' || window.top !== window) return;

  // Every tab of Aero is a window of its own to Chromium, and so is this popup.
  // "The active tab of this window" has to mean the page the user looks at.
  const tabs = chrome.tabs;
  if (tabs) {
    const query = tabs.query.bind(tabs);
    const front = async (want) => {
      // WebView2 calls none of its windows "normal".
      const { active, currentWindow, lastFocusedWindow, windowId, windowType, ...rest } = want;
      const all = (await query({ ...rest, active: true })).filter((t) => !(t.url || '').startsWith(location.origin));
      all.sort((a, b) => (b.url === PAGE) - (a.url === PAGE) || (b.lastAccessed || 0) - (a.lastAccessed || 0));
      return all.slice(0, 1);
    };
    const here = (w) => w.currentWindow || w.lastFocusedWindow || w.windowId === -2;
    tabs.query = (want, done) => {
      const found = want.active && here(want) ? front(want) : query(want);
      return done ? void found.then(done) : found;
    };
    // New tabs belong in Aero's window.
    tabs.create = (want, done) => {
      window.open(want.url ? new URL(want.url, location.href).href : 'about:blank', '_blank');
      const made = Promise.resolve({ id: -1, windowId: -1, index: 0, active: true, url: want.url });
      return done ? void made.then(done) : made;
    };
  }
  const about = chrome.runtime.getManifest();
  const options = (about.options_ui && about.options_ui.page) || about.options_page;
  if (options) {
    chrome.runtime.openOptionsPage = (done) => {
      window.open(chrome.runtime.getURL(options), '_blank');
      return done ? void done() : Promise.resolve();
    };
  }

  // The popup is as large as its content, up to Chrome's limits.
  const tell = console.debug.bind(console);
  let last = '';
  const measure = () => {
    const r = document.documentElement.getBoundingClientRect();
    const size = Math.min(800, Math.max(25, Math.ceil(r.width))) + 'x' + Math.min(600, Math.max(25, Math.ceil(r.height)));
    if (size !== last) tell('aero-popup ' + (last = size));
  };
  addEventListener('DOMContentLoaded', () => {
    const root = document.documentElement;
    root.style.width = 'max-content';
    root.style.maxWidth = '800px';
    root.style.height = 'auto';
    new ResizeObserver(measure).observe(root);
    measure();
  });
})();
