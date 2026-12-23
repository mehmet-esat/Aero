// Knows whether a page plays something, also when its player is not part of
// the document. Runs before the page's own scripts. `send` tells the browser
// that sound started; the function given back answers whether it goes on.
(send => {
  const PLAYING = 1, MIXER = 8;
  const loud = new Set(), known = new WeakSet(), mixers = new Set();
  const look = m => {
    if (!m.paused && !m.ended && !m.muted && m.volume > 0) {
      if (!loud.size) send();
      loud.add(m);
    } else loud.delete(m);
  };
  const names = ['play', 'playing', 'pause', 'ended', 'volumechange', 'emptied'];
  const onEvent = e => look(e.currentTarget);
  const watch = m => {
    if (known.has(m)) return;
    known.add(m);
    // On the element itself: one taken out of the document is still heard of.
    for (const n of names) m.addEventListener(n, onEvent);
    look(m);
  };
  for (const n of names)
    document.addEventListener(n, e => e.target instanceof HTMLMediaElement && watch(e.target), true);
  // Players that never enter the document start here.
  const media = HTMLMediaElement.prototype;
  media.play = new Proxy(media.play, {
    apply(play, m, args) {
      if (m instanceof HTMLMediaElement) watch(m);
      return Reflect.apply(play, m, args);
    },
  });
  for (const name of ['AudioContext', 'webkitAudioContext'])
    if (window[name])
      window[name] = new Proxy(window[name], {
        construct(C, args, to) {
          const c = Reflect.construct(C, args, to);
          mixers.add(new WeakRef(c));
          return c;
        },
      });
  return () => {
    let bits = 0;
    for (const m of loud) if (!m.paused && !m.ended && !m.muted && m.volume > 0) bits |= PLAYING;
    for (const r of mixers) {
      const c = r.deref();
      if (!c || c.state === 'closed') mixers.delete(r);
      else if (c.state === 'running') bits |= MIXER;
    }
    return bits;
  };
})
