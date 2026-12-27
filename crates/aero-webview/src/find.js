(() => {
  const w = window.chrome?.webview;
  if (!w) return;
  const send = w.postMessage.bind(w), waiting = new Map();
  let next = 0;
  w.addEventListener('message', e => {
    const m = typeof e.data === 'string' && /^aero\.hide (\d+)\n/.exec(e.data);
    if (!m) return;
    e.stopImmediatePropagation();
    waiting.get(+m[1])?.(e.data.slice(m[0].length));
    waiting.delete(+m[1]);
  });
  return (classes, ids) => new Promise(done => {
    waiting.set(++next, done);
    send(`aero.hide ${next}\n${classes.join(' ')}\n${ids.join(' ')}`);
  });
})()
