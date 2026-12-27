// Hides ad elements in one page or frame. Called before the page's own scripts, so what it
// needs later is taken now, before the page can replace it. `find` asks for selectors by
// classes and ids, where the engine has another way than a scheme of its own.
((css, generic, query, find) => {
  const doc = document, get = fetch, sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  // Some sites set their own list of sheets and drop ours.
  const attach = () => { if (!doc.adoptedStyleSheets.includes(sheet)) doc.adoptedStyleSheets = [...doc.adoptedStyleSheets, sheet]; };
  attach();
  doc.addEventListener('DOMContentLoaded', attach);
  addEventListener('load', attach);
  if (!generic) return;

  const seen = new Set();
  let classes = [], ids = [], waiting = false;
  const note = (list, mark, name) => { if (name && !seen.has(mark + name)) { seen.add(mark + name); list.push(name); } };
  const look = e => { if (e.id) note(ids, '#', e.id); for (const c of e.classList) note(classes, '.', c); };
  const ask = async () => {
    waiting = false;
    attach();
    if (!classes.length && !ids.length) return;
    const c = classes.splice(0, 400), i = ids.splice(0, 200);
    if (classes.length || ids.length) later();
    try {
      const text = find ? await find(c, i)
        : await (await get(`aerofilter://hide/?${query}&c=${encodeURIComponent(c.join(' '))}&i=${encodeURIComponent(i.join(' '))}`)).text();
      for (const s of text.split('\n')) if (s) try { sheet.insertRule(`${s}{display:none!important}`); } catch {}
    } catch {}
  };
  const wait = setTimeout;
  const later = () => { if (!waiting) { waiting = true; wait(ask, seen.size < 2000 ? 40 : 300); } };
  new MutationObserver(changes => {
    for (const m of changes) {
      if (m.type === 'attributes') look(m.target);
      else for (const n of m.addedNodes) if (n.nodeType === 1) { look(n); for (const e of n.querySelectorAll('[class],[id]')) look(e); }
    }
    if (classes.length || ids.length) later();
  }).observe(doc, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'id'] });
})
