// Tells when a page is refused a format it wants to play. Runs before the page's own
// scripts and changes nothing for them. Asking alone says little: YouTube asks for
// everything and plays what there is.
(send => {
  const source = window.MediaSource?.prototype;
  if (!source) return;
  // A player in a frame counts once the user clicks in it, which may come later.
  let told = false;
  const tell = () => {
    send();
    if (!told && window !== window.top) addEventListener('click', () => send(), true);
    told = true;
  };
  source.addSourceBuffer = new Proxy(source.addSourceBuffer, {
    apply(add, it, args) {
      try {
        return Reflect.apply(add, it, args);
      } catch (e) {
        if (e.name === 'NotSupportedError') tell();
        throw e;
      }
    },
  });
})
