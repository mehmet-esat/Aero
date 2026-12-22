// Swaps the page's texts for translated ones, in place: no element is moved or
// replaced, so scripts of the page keep working. `send(id, json)` asks the
// browser; id -1 reports that everything asked for so far has been answered.
(send => {
  const SKIP = 'script,style,noscript,template,code,pre,kbd,samp,textarea,input,select,svg,math,[contenteditable=""],[contenteditable=true],[translate=no],.notranslate';
  const INLINE = /^(A|ABBR|B|BDI|BIG|CITE|DEL|DFN|EM|FONT|I|INS|LABEL|MARK|Q|S|SMALL|SPAN|STRONG|SUB|SUP|TIME|U|WBR)$/;
  const original = new Map(), ours = new Map(), queue = [], waiting = new Map();
  let next = 0, budget = 200000, stopped = false;
  const later = setTimeout;

  const block = n => { let e = n.parentElement; while (e && INLINE.test(e.tagName) && e.parentElement) e = e.parentElement; return e; };
  const collect = root => {
    if (root.nodeType === 1 && root.closest(SKIP)) return;
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, n =>
      n.nodeType === 1 ? (n.matches(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP) : NodeFilter.FILTER_ACCEPT);
    let group = null, home = null;
    const close = () => {
      if (group && group.some(n => /\p{L}{2}/u.test(n.nodeValue))) queue.push(group);
      group = null;
    };
    for (let n = root.nodeType === 3 ? root : walk.nextNode(); n; n = root.nodeType === 3 ? null : walk.nextNode()) {
      if (!n.nodeValue.trim() || original.has(n)) continue;
      const b = block(n);
      if (b !== home) { close(); home = b; }
      (group ??= []).push(n);
    }
    close();
  };
  const escape = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
  const unescape = s => s.replace(/&(amp|lt|gt|quot|#39|apos);/g, (_, c) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'", apos: "'" })[c]);
  // One text goes as it is; several belong to one sentence and are marked.
  const pack = g => g.length === 1 ? escape(g[0].nodeValue.trim()) : g.map((n, i) => `<x${i}>${escape(n.nodeValue.trim())}</x${i}>`).join(' ');
  const put = (n, text) => {
    const old = n.nodeValue;
    const value = old.match(/^\s*/)[0] + unescape(text).trim() + old.match(/\s*$/)[0];
    original.set(n, old); ours.set(n, value);
    n.nodeValue = value;
  };
  const unpack = (g, text) => {
    if (g.length === 1) return put(g[0], text);
    for (const m of text.matchAll(/<x(\d+)>([\s\S]*?)<\/x\1>/g)) if (g[m[1]]) put(g[m[1]], m[2]);
  };
  const pump = () => {
    while (!stopped && queue.length && waiting.size < 4) {
      const groups = [], texts = [];
      for (let size = 0; queue.length && groups.length < 40 && size < 4000;) {
        const g = queue.shift(), t = pack(g);
        if ((budget -= t.length) < 0) { queue.length = 0; break; }
        groups.push(g); texts.push(t); size += t.length;
      }
      if (!groups.length) break;
      waiting.set(++next, groups);
      send(next, JSON.stringify(texts));
    }
    if (!waiting.size) send(-1, '');
  };
  let timer = 0;
  const watch = new MutationObserver(list => {
    for (const m of list) for (const n of m.addedNodes) if (n.nodeType === 1 || n.nodeType === 3) collect(n);
    if (queue.length && !timer) timer = later(() => { timer = 0; pump(); }, 400);
  });
  collect(document.body);
  watch.observe(document.body, { childList: true, subtree: true });
  pump();
  return {
    reply(id, json) {
      const groups = waiting.get(id);
      waiting.delete(id);
      if (stopped || !groups) return;
      if (!json) { stopped = true; queue.length = 0; return; }
      const texts = JSON.parse(json);
      groups.forEach((g, i) => { if (typeof texts[i] === 'string') unpack(g, texts[i]); });
      pump();
    },
    undo() {
      stopped = true; watch.disconnect(); queue.length = 0;
      for (const [n, old] of original) if (n.nodeValue === ours.get(n)) n.nodeValue = old;
    },
  };
})
