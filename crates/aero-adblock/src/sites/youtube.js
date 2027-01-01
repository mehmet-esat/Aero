// Runs before YouTube's own code: takes the ads out of the player's answers, so that the
// video starts at once. Whatever still gets through is skipped.
//
// Taking them out is not enough: the server knows which ads it gave and holds the video back
// for about as long as they last. So the player also asks in a way that gets it no ads.
(() => {
  const KEYS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const NO_ADS = '\x78\x01\x60\x01';
  // Shorts are asked for like this. They do not wait, and will not play if it is changed.
  const SHORTS = '\xf0\x01\x01';
  // Fields of a protobuf message can be added at its end; what the link itself says stays.
  const withoutAds = params => {
    let own = '';
    try {
      own = atob(decodeURIComponent(params ?? '').replace(/-/g, '+').replace(/_/g, '/'));
    } catch {}
    return own.startsWith(SHORTS) || own.endsWith(NO_ADS) ? params : encodeURIComponent(btoa(own + NO_ADS).replace(/\+/g, '-').replace(/\//g, '_'));
  };
  // The videos asked for without ads, and those YouTube then would not play.
  const asked = new Set(), refused = new Set();
  const ask = o => {
    if (location.pathname.startsWith('/shorts')) return;
    for (const r of [o, o?.playerRequest]) {
      if (!r?.videoId || !r.playbackContext?.contentPlaybackContext || refused.has(r.videoId)) continue;
      const params = withoutAds(r.params);
      if (params === r.params) continue;
      r.params = params;
      asked.add(r.videoId);
    }
  };
  // Has the player ask for the video once more, if that is still the one it shows.
  const again = (id, from, tries = 500) => {
    if (document.hidden) return document.addEventListener('visibilitychange', () => again(id, from), { once: true });
    const player = document.querySelector('#movie_player');
    const now = player?.getVideoData?.()?.video_id;
    if (!now || !player.loadVideoById) return tries && setTimeout(again, 20, id, from, tries - 1);
    if (now === id && !(player.querySelector('video')?.readyState > 2)) player.loadVideoById(id, from);
  };
  const answered = p => {
    const status = p.playabilityStatus.status, id = p.videoDetails?.videoId ?? (asked.size === 1 ? [...asked][0] : null);
    if (!asked.delete(id)) return;
    // Asked for like this, a video is told to start without sound.
    delete p.playerConfig?.audioConfig?.muteOnStart;
    if (status === 'OK' || status === 'LIVE_STREAM_OFFLINE') return;
    refused.add(id);
    again(id, 0);
  };
  const clean = o => {
    if (!o || typeof o !== 'object') return o;
    for (const x of Array.isArray(o) ? o : [o]) {
      if (!x || typeof x !== 'object') continue;
      for (const p of [x, x.playerResponse]) {
        if (!p || typeof p !== 'object') continue;
        for (const k of KEYS) if (k in p) delete p[k];
        if (p.playabilityStatus) answered(p);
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
  const wrap = (owner, name, after, before) => {
    owner[name] = new Proxy(owner[name], { apply: (f, self, args) => { before?.(args[0]); return after(Reflect.apply(f, self, args)); } });
  };
  wrap(JSON, 'parse', clean);
  wrap(JSON, 'stringify', text => text, ask);
  wrap(Response.prototype, 'json', p => p.then(clean));
  // The answer that came with the page was asked for before this ran.
  const first = v => {
    const id = v?.videoDetails?.videoId;
    if (!id || location.pathname !== '/watch' || !KEYS.some(k => k in v)) return;
    const from = v.playerConfig?.playbackStartConfig?.startSeconds ?? 0;
    document.addEventListener('DOMContentLoaded', () => again(id, from), { once: true });
  };
  for (const name of ['ytInitialPlayerResponse', 'ytInitialReelWatchSequenceResponse']) {
    let value;
    Object.defineProperty(window, name, { configurable: true, enumerable: true, get: () => value, set: v => { first(v); value = clean(v); } });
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
