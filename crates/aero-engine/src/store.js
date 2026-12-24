(add => {
  // The store marks its button only by this name; the words are for the day it changes.
  const words = /^(add to chrome|chrome['’]a ekle|zu chrome hinzufügen|hinzufügen|ajouter à chrome|(añadir|agregar) a chrome|добавить в chrome|установить|remove from chrome|chrome['’]dan kaldır)$/i;
  const ours = b => b && /\/detail\//.test(location.pathname) &&
    (b.getAttribute('jsname') === 'wQO0od' || words.test(b.innerText.trim()));
  // The store acts on the press already, so the press must not reach it either.
  for (const kind of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'keydown'])
    addEventListener(kind, e => {
      const b = e.target?.closest?.('button');
      if (!e.isTrusted || !ours(b)) return;
      const key = kind === 'keydown';
      if (key && e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (kind === 'click' || key) add();
    }, true);
  // Say where it goes.
  let due = 0;
  const name = () => {
    due = 0;
    for (const b of document.querySelectorAll('button')) {
      if (!ours(b)) continue;
      const w = document.createTreeWalker(b, NodeFilter.SHOW_TEXT);
      while (w.nextNode()) {
        const t = w.currentNode;
        const said = t.data.replace(/chrome['’]a/i, 'Aero’ya').replace(/chrome/i, 'Aero');
        if (said !== t.data) t.data = said;
      }
    }
  };
  const later = setTimeout;
  new MutationObserver(() => { due ||= later(name, 200) }).observe(document, { childList: true, subtree: true });
})
