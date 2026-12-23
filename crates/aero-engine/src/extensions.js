// Runs in chrome://extensions, in a browser nobody sees. WANT is what should work:
// [id, version, whether its files are new although the version is not].
(async () => {
  const tell = console.log.bind(console);
  const dev = chrome.developerPrivate;
  const all = () => dev.getExtensionsInfo({ includeDisabled: true, includeTerminated: true });
  const failed = [];
  const attempt = async (what) => {
    try {
      const said = await what();
      if (said && said.error) failed.push(said.error);
    } catch (e) {
      failed.push(String((e && e.message) || e));
    }
  };
  const turn = (id, on) => attempt(() => chrome.management.setEnabled(id, on));
  const want = WANT;
  try {
    // Without it Chromium takes in no folders.
    await dev.updateProfileConfiguration({ inDeveloperMode: true });
    const there = new Map((await all()).map((e) => [e.id, e]));
    for (const e of there.values()) {
      if (e.state === 'ENABLED' && !want.some((w) => w[0] === e.id)) await turn(e.id, false);
    }
    for (const [i, [id, version, fresh]] of want.entries()) {
      const has = there.get(id);
      if (!has || has.version !== version || fresh) {
        // Chromium asks for the folder now, and is told the one with this number.
        tell('aero-next ' + i);
        await attempt(() => dev.loadUnpacked({ failQuietly: true, populateError: true }));
      }
      const is = (await all()).find((e) => e.id === id);
      if (is && is.state !== 'ENABLED') await turn(id, true);
    }
  } catch (e) {
    failed.push(String((e && e.message) || e));
  }
  let works = [];
  try {
    works = (await all()).filter((e) => e.state === 'ENABLED').map((e) => e.id + '@' + e.version);
  } catch {}
  tell('aero-done ' + works.join(',') + ' ' + failed.join('; '));
})();
