// Runs in an extension's background script when its popup opens. Every tab of Aero is a
// window of its own to WebView2, and so is the popup: asked for the active tab, it would
// name the popup. The page the user looks at is meant. And there are no "normal" windows.
((page) => {
  const tabs = self.chrome?.tabs;
  if (!tabs?.query) return;
  if (tabs.query.aero) return void (tabs.query.aero.page = page);
  const know = { page };
  const query = tabs.query.bind(tabs);
  const own = (t) => (t.url || '').startsWith(self.location.origin);
  const ask = async ({ windowType, ...want }) => {
    if (windowType && windowType !== 'normal') want.windowType = windowType;
    const found = await query(want);
    if (!want.active || !found.length || !found.every(own)) return found;
    const { currentWindow, lastFocusedWindow, windowId, ...rest } = want;
    const all = (await query(rest)).filter((t) => !own(t));
    all.sort((a, b) => (b.url === know.page) - (a.url === know.page) || (b.lastAccessed || 0) - (a.lastAccessed || 0));
    return all.slice(0, 1);
  };
  tabs.query = (want, done) => (done ? void ask(want).then(done) : ask(want));
  tabs.query.aero = know;
})(PAGE)
