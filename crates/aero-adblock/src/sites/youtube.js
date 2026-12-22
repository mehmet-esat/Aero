// Runs before YouTube's own code: takes the ads out of the player's answers, so that the
// video starts at once. Whatever still gets through is skipped.
(() => {
  const KEYS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const clean = o => {
    if (!o || typeof o !== 'object') return o;
    for (const x of Array.isArray(o) ? o : [o]) {
      if (!x || typeof x !== 'object') continue;
      for (const p of [x, x.playerResponse]) {
        if (p && typeof p === 'object') for (const k of KEYS) if (k in p) delete p[k];
      }
      // Ads between Shorts.
      const list = x.entries ?? x.reelWatchSequenceResponse?.entries;
      if (Array.isArray(list)) {
        const keep = list.filter(e => !e?.command?.reelWatchEndpoint?.adClientParams?.isAd);
        if (keep.length !== list.length) list.splice(0, list.length, ...keep);
      }
    }
    return o;
  };
  // A proxy looks like the function it stands for.
  const wrap = (owner, name, after) => {
    owner[name] = new Proxy(owner[name], { apply: (f, self, args) => after(Reflect.apply(f, self, args)) });
  };
  wrap(JSON, 'parse', clean);
  wrap(Response.prototype, 'json', p => p.then(clean));
  for (const name of ['ytInitialPlayerResponse', 'ytInitialReelWatchSequenceResponse']) {
    let value;
    Object.defineProperty(window, name, { configurable: true, enumerable: true, get: () => value, set: v => { value = clean(v); } });
  }
  const skip = () => {
    const player = document.querySelector('.html5-video-player.ad-showing');
    if (!player) return;
    player.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern')?.click();
    const video = player.querySelector('video');
    if (video && video.duration > 0 && video.duration < 300 && video.currentTime < video.duration - 0.2) video.currentTime = video.duration;
  };
  document.addEventListener('timeupdate', skip, true);
  document.addEventListener('playing', skip, true);
})();
