// Is there a video on the screen that this engine cannot play? Returns 0, 1 if it is
// what the page is about, 2 if it is one thing among others or in a frame that the
// user has clicked in; 4 is added when waiting longer will not change it.
// `HINT`: 1 if the page has fetched a stream, 2 if the stream or the page itself said
// that it has only formats that are missing here.
(() => {
  if (document.hidden) return 0;
  const hint = HINT;
  const top = window === window.top;
  // Advertisements play in frames that nobody asked for.
  if (!top && !navigator.userActivation?.hasBeenActive) return 0;
  const videos = [];
  const walk = root => {
    for (const e of root.querySelectorAll('*')) {
      if (e instanceof HTMLVideoElement) videos.push(e);
      if (e.shadowRoot) walk(e.shadowRoot);
    }
  };
  walk(document);
  let main = 0, other = 0;
  for (const v of videos) {
    const r = v.getBoundingClientRect();
    if (r.width < 200 || r.height < 110 || r.bottom <= 0 || r.right <= 0 || r.top >= innerHeight || r.left >= innerWidth) continue;
    if (v.readyState >= 2 && v.videoWidth > 0) return 0;
    const failed = v.error?.code === 4;
    // An idle one waits for a click.
    const empty = hint && v.readyState === 0 && v.networkState !== HTMLMediaElement.NETWORK_IDLE;
    if (!failed && !empty) continue;
    const sure = failed || hint === 2 ? 4 : 0;
    if (top && r.width >= 640 && r.width >= innerWidth * 0.45) main |= 1 | sure;
    else other |= 2 | sure;
  }
  return main || other;
})()
