// Runs in an extension's background script when its popup opens. Every tab of Aero is a
// window of its own to WebView2, and so is the popup: asked for the active tab, it would
// name the popup, or whichever tab had the focus before. As long as the popup is open, the
// page the user looks at is meant. And there are no "normal" windows.
((page, popup) => {
  const tabs = self.chrome?.tabs;
  if (!tabs?.query) return;
  if (tabs.query.aero) return void Object.assign(tabs.query.aero, { page, popup });
  const know = { page, popup };
  const query = tabs.query.bind(tabs);
  const own = (t) => t.url === know.popup;
  const ask = async ({ windowType, ...want }) => {
    if (windowType && windowType !== 'normal') want.windowType = windowType;
    const { currentWindow, lastFocusedWindow, windowId, ...rest } = want;
    const here = want.active && (currentWindow || lastFocusedWindow || windowId === -2);
    if (!here || !(await query({})).some(own)) return query(want);
    const all = (await query(rest)).filter((t) => !own(t));
    all.sort((a, b) => (b.url === know.page) - (a.url === know.page) || (b.lastAccessed || 0) - (a.lastAccessed || 0));
    return all.slice(0, 1);
  };
  tabs.query = (want, done) => (done ? void ask(want).then(done) : ask(want));
  tabs.query.aero = know;
})(PAGE, POPUP)
