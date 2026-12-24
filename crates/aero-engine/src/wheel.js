// Reports Ctrl+wheel that the page did not use itself: maps and drawing sites zoom
// their own content with it. `send` gets how far the wheel turned, in screen pixels.
//
// Chromium zooms with Ctrl+wheel too, in steps that grow to 100 points. It leaves an event
// alone that was taken, but a listener that can take one makes all scrolling wait
// for the page. So there is one only while Ctrl is down, or shortly after a first notch
// where the page does not have the keyboard. An event that slips through is corrected
// by Aero's own zoom, which comes later.
(send => {
  const later = setTimeout, drop = clearTimeout;
  const add = addEventListener.bind(window), remove = removeEventListener.bind(window);
  // A touchpad pinch comes as Ctrl+wheel with whole notches but hardly any way.
  // Chromium enlarges the page for it by itself.
  const pinch = e => !e.deltaMode && Math.abs(e.deltaY) * 5 < Math.abs(e.wheelDeltaY);
  const zooms = e => e.isTrusted && e.ctrlKey && !pinch(e);
  let taken, timer;
  const take = e => {
    if (!zooms(e) || !e.cancelable || e.defaultPrevented) return;
    taken = e;
    e.preventDefault();
  };
  const off = () => { drop(timer); remove('wheel', take); };
  // Added anew each time, to come after the page's own.
  const on = () => { off(); add('wheel', take, { passive: false }); timer = later(off, 1000); };
  add('keydown', e => { if (e.isTrusted && e.key === 'Control') on(); }, true);
  add('keyup', e => { if (e.isTrusted && e.key === 'Control') off(); }, true);
  add('wheel', e => {
    if (!zooms(e)) return;
    on();
    // The event's numbers shrink as the page is zoomed; the pixel ratio undoes that.
    const turned = e.wheelDeltaY * devicePixelRatio;
    later(() => {
      if (taken === e || !e.defaultPrevented) send(turned);
      if (taken === e) taken = null;
    }, 0);
  }, { passive: true, capture: true });
})
