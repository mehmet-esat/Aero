// Shows the text of a page without all that is around it. Runs in the page, above
// it: pictures and links stay the page's own, and nothing of the page is changed.
// `send(what, text)` tells the browser; the numbers are those of `reader.rs`.
(send => {
  const POSSIBLE = 1, OPENED = 2, CLOSED = 3, LOOK = 4, NOTHING = 5;
  const BESIDE = /advert|\bads?\b|-ad-|banner|breadcrumb|combx|comment|cookie|consent|disqus|editsection|\bfoot|gdpr|infobox|masthead|menu|modal|\bnav|navbox|newsletter|outbrain|pager|pagination|popup|promo|recommend|related|remark|replies|\brss\b|share|sharing|shoutbox|sidebar|sidenav|skyscraper|social|sponsor|subscri|supplemental|taboola|\btoc\b|toolbar|widget|yorum|reklam|paylas|ilgili-/i;
  const TEXT = /article|body|column|content|entry|haber|icerik|main|post|shadow|story|text|yazi/i;
  const ROLES = /^(menu|menubar|navigation|complementary|alert|alertdialog|dialog|banner|contentinfo|search|toolbar|tablist)$/;
  const DROP = new Set('SCRIPT STYLE NOSCRIPT TEMPLATE LINK META NAV ASIDE FOOTER BUTTON INPUT SELECT TEXTAREA LABEL OBJECT EMBED CANVAS AUDIO DIALOG SLOT svg'.split(' '));
  const INLINE = new Set('A ABBR B BDI BDO CITE CODE DEL DFN EM I INS KBD MARK Q S SAMP SMALL STRONG SUB SUP TIME U VAR'.split(' '));
  const LEAF = new Set('P H1 H2 H3 H4 H5 H6'.split(' '));
  const HOLDER = new Set('LI BLOCKQUOTE TD TH DD DT FIGCAPTION CAPTION'.split(' '));
  const FRAME = new Set('UL OL DL TABLE THEAD TBODY TFOOT TR FIGURE'.split(' '));
  const BLOCKS = 'p,div,section,article,ul,ol,dl,table,figure,blockquote,pre,h1,h2,h3,h4,h5,h6,img,video,hr';
  const el = (tag, name, text) => {
    const e = document.createElement(tag);
    if (name) e.className = name;
    if (text) e.textContent = text;
    return e;
  };
  const textOf = e => e.textContent.replace(/\s+/g, ' ').trim();
  const names = e => `${e.getAttribute('class') || ''} ${e.id || ''}`;
  const linked = (e, all = textOf(e).length) => {
    let n = 0;
    for (const a of e.getElementsByTagName('a')) if (!/^#/.test(a.getAttribute('href') || '')) n += textOf(a).length;
    return all ? n / all : 0;
  };
  const seen = e => e.checkVisibility({ visibilityProperty: true }) || getComputedStyle(e).display === 'contents';
  const beside = e => {
    if (DROP.has(e.tagName) || ROLES.test(e.getAttribute('role') || '')) return true;
    if (/^(BODY|ARTICLE|MAIN|A|P|PRE|CODE|H1|H2|H3)$/.test(e.tagName)) return false;
    const n = names(e);
    return BESIDE.test(n) && !TEXT.test(n) && !e.querySelector('main, [role=main], h1');
  };

  // Many long paragraphs mean something to read.
  const probe = () => {
    if (location.pathname === '/' || !document.body) return false;
    const enough = /article/i.test(document.querySelector('meta[property="og:type"]')?.content || '') ? 12 : 22;
    let sum = 0;
    for (const p of document.querySelectorAll('p, pre, blockquote, div:has(> br), font:has(> br)')) {
      const length = textOf(p).length;
      if (length < 140 || p.closest('li, nav, aside, footer, form') || !seen(p)) continue;
      sum += Math.sqrt(length - 140);
      if (sum > enough) return true;
    }
    return false;
  };

  // The part of the page that holds the most text: paragraphs give points to what
  // they lie in, and links take them away. After Arc90's Readability.
  const find = () => {
    const points = new Map(), out = new Map();
    const aside = e => {
      if (!e || e === document.body) return false;
      if (!out.has(e)) out.set(e, beside(e) || aside(e.parentElement));
      return out.get(e);
    };
    const start = e => {
      const n = names(e);
      let p = { DIV: 5, ARTICLE: 20, MAIN: 12, PRE: 3, TD: 3, BLOCKQUOTE: 3, UL: -3, OL: -3, DL: -3, LI: -3, FORM: -3 }[e.tagName] || 0;
      if (BESIDE.test(n)) p -= 25;
      if (TEXT.test(n)) p += 25;
      if (e.getAttribute('itemprop') === 'articleBody') p += 50;
      return p;
    };
    for (const p of document.body.querySelectorAll('p, pre, td, blockquote, div, section')) {
      let text = '';
      if (/^(DIV|SECTION)$/.test(p.tagName)) {
        for (const n of p.childNodes) if (n.nodeType === 3 || INLINE.has(n.nodeName) || n.nodeName === 'SPAN') text += n.textContent;
        text = text.replace(/\s+/g, ' ').trim();
      } else if (!p.querySelector('p')) text = textOf(p);
      if (text.length < 25 || aside(p) || !seen(p)) continue;
      const gain = 1 + (text.match(/[,،、，]/g) || []).length + Math.min(3, text.length / 100);
      let e = /^(DIV|SECTION)$/.test(p.tagName) ? p : p.parentElement;
      for (let level = 0; e && e !== document.documentElement && level < 5; level++, e = e.parentElement) {
        if (!points.has(e)) points.set(e, start(e));
        points.set(e, points.get(e) + gain / (level === 0 ? 1 : level === 1 ? 2 : level * 3));
      }
    }
    const best = [...points].map(([e, p]) => [e, p > 0 ? p * (1 - linked(e)) : p]).sort((a, b) => b[1] - a[1]);
    if (!best.length) return null;
    let [top, high] = best[0];
    const value = new Map(best);
    // Text that is spread over several boxes: what holds most of them.
    const others = best.slice(1, 8).filter(([, p]) => p > high * 0.7).map(([e]) => e);
    for (let e = top.parentElement; others.length > 1 && e && e !== document.documentElement; e = e.parentElement)
      if (others.filter(o => e.contains(o)).length > 1) { top = e; break; }
    for (let e = top.parentElement, last = high; e && e !== document.body; e = e.parentElement) {
      const p = value.get(e) ?? 0;
      if (p > last) { top = e; last = p; } else if (p < high / 3) break;
    }
    while (top !== document.body && top.parentElement?.children.length === 1) top = top.parentElement;
    high = value.get(top) ?? high;
    // Its neighbours, if they are text as well.
    if (top === document.body || !top.parentElement) return [top];
    return [...top.parentElement.children].filter(e => {
      if (e === top) return true;
      if (beside(e) || !seen(e)) return false;
      if ((value.get(e) ?? 0) > Math.max(10, high * 0.2)) return true;
      const length = textOf(e).length;
      if (e.tagName !== 'P') return length > 500 && linked(e, length) < 0.2 && e.getElementsByTagName('p').length > 1;
      return length > 80 && linked(e, length) < 0.25;
    });
  };

  // Copies `roots` with nothing but text, pictures, lists and tables.
  const copy = (roots, title) => {
    const all = roots.reduce((n, e) => n + textOf(e).length, 0);
    const ids = new Map(), pictures = new Set();
    const url = (value, kinds) => {
      // An empty one would be the page's own.
      if (!value) return '';
      try { const u = new URL(value, document.baseURI); return kinds.test(u.protocol) ? u.href : ''; } catch { return ''; }
    };
    // The sharpest one the page offers that is not far too large.
    const sharp = n => {
      let best = '', width = n.naturalWidth || 0;
      const own = n.closest('picture');
      for (const s of [n, ...own ? own.querySelectorAll('source') : []])
        for (const [, to, w] of (s.srcset || s.dataset.srcset || '').matchAll(/([^\s,]\S*)\s+(\d+)w/g))
          if (+w > width && +w <= 2000) { best = to; width = +w; }
      return best;
    };
    const picture = n => {
      if (!n || n.useMap || title && n.alt === title || /avatar|logo|\bicon|pixel|tracking/i.test(names(n))) return null;
      const d = n.dataset, first = s => (s || '').trim().split(/[\s,]+/)[0];
      const later = d.src || d.lazySrc || d.original || d.lazy || first(d.srcset) || first(d.lazySrcset);
      const there = n.complete && n.naturalWidth > 2;
      const src = url(!there && later || n.currentSrc || n.src || later, /^(https?|data|blob):$/);
      const box = n.getBoundingClientRect();
      if (!src || pictures.has(src) || !there && !later && n.loading !== 'lazy') return null;
      const c = el('img');
      c.src = src; c.alt = n.alt;
      const small = there && (n.naturalHeight < 60 || n.naturalWidth < 60 || box.height && box.height < 48);
      if (small) {
        const line = (n.closest('a') || n).parentElement;
        if (!box.height || ![...line.childNodes].some(t => t.nodeType === 3 && t.nodeValue.trim()) && !/math/i.test(names(n))) return null;
        c.className = /math|\.svg|latex/i.test(src + names(n)) ? 'small drawn' : 'small';
        c.width = Math.round(box.width); c.height = Math.round(box.height);
      } else {
        pictures.add(src);
        c.loading = 'lazy';
        const better = url(sharp(n), /^https?:$/);
        if (better) c.src = better;
        else if (there) { c.width = n.naturalWidth; c.height = n.naturalHeight; }
      }
      return c;
    };
    const skip = n => {
      if (DROP.has(n.tagName) || beside(n) && textOf(n).length <= all / 3) return true;
      if (/^(IMG|PICTURE|VIDEO|BR|HR|math)$/.test(n.tagName)) return false;
      if (!seen(n)) return true;
      if (!/^(DIV|SECTION|UL|OL|TABLE|FORM)$/.test(n.tagName)) return false;
      const length = textOf(n).length;
      if (n.tagName === 'FORM') return n.querySelector('input:not([type=hidden]), textarea') && length < 500;
      // A few links are the way to somewhere else, not text.
      return length > 0 && length < Math.min(600, all / 4) && !n.closest('table table') && linked(n, length) > 0.6 && n.getElementsByTagName('a').length > 1;
    };
    const remember = (n, c) => {
      if (n.id) ids.set(n.id, c);
      if (n.name && n.tagName === 'A') ids.set(n.name, c);
    };
    const start = (n) => {
      const c = el(n.tagName === 'H1' ? 'h2' : n.tagName);
      remember(n, c);
      if (n.tagName === 'A') { const to = url(n.getAttribute('href'), /^(https?|mailto):$/); if (to) c.href = to; }
      for (const a of ['colspan', 'rowspan', 'start', 'reversed', 'dir', 'lang']) if (n.hasAttribute(a)) c.setAttribute(a, n.getAttribute(a));
      return c;
    };
    const math = n => { const c = n.cloneNode(true); c.querySelectorAll('annotation, annotation-xml').forEach(a => a.remove()); return c; };
    const inline = (from, to) => {
      for (const n of from.childNodes) {
        if (n.nodeType === 3) to.append(n.nodeValue);
        if (n.nodeType !== 1 || skip(n)) continue;
        if (n.tagName === 'BR') to.append(el('br'));
        else if (n.tagName === 'math') to.append(math(n));
        else if (n.tagName === 'IMG') { const c = picture(n); if (c) to.append(c); }
        else if (INLINE.has(n.tagName)) { const c = start(n); inline(n, c); if (c.hasChildNodes() || ids.has(n.id)) to.append(c); }
        else { remember(n, to); inline(n, to); }
      }
    };
    // Loose text becomes a paragraph; two line breaks end it.
    const pour = (from, to, at) => {
      const line = () => at.p ??= to.appendChild(el('p'));
      for (const n of from.childNodes) {
        if (n.nodeType === 3) { if (at.p || n.nodeValue.trim()) line().append(n.nodeValue); continue; }
        if (n.nodeType !== 1 || skip(n)) continue;
        const tag = n.tagName;
        if (tag === 'BR') {
          if (at.p?.lastChild?.nodeName === 'BR') { at.p.lastChild.remove(); at.p = null; } else if (at.p) at.p.append(el('br'));
        } else if (tag === 'math') line().append(math(n));
        else if (tag === 'IMG') {
          const c = picture(n);
          if (c?.className) line().append(c); else if (c) { at.p = null; to.append(c); }
        } else if (tag === 'HR') { at.p = null; to.append(el('hr')); }
        else if (tag === 'VIDEO') {
          const src = url(n.currentSrc || n.src, /^https?:$/);
          if (!src) continue;
          const c = el('video');
          c.src = src; c.controls = true; c.preload = 'metadata'; if (n.poster) c.poster = n.poster;
          at.p = null; to.append(c);
        } else if (tag === 'IFRAME') {
          const id = /^https:\/\/(?:www\.)?youtube(?:-nocookie)?\.com\/embed\/([\w-]{6,20})/.exec(n.src)?.[1];
          if (!id) continue;
          const a = el('a', 'film', say.video);
          a.href = `https://www.youtube.com/watch?v=${id}`;
          at.p = null; to.append(a);
        } else if (tag === 'PRE') { at.p = null; const c = start(n); c.textContent = n.innerText.replace(/\n+$/, ''); to.append(c); }
        else if (LEAF.has(tag)) {
          at.p = null;
          const c = start(n);
          inline(n, c);
          const text = textOf(c);
          if (/^H[1-4]$/.test(tag) && text && title.includes(text) && text.length > title.length / 2) { ids.set(n.id, to); continue; }
          if (text || c.querySelector('img, math')) to.append(c);
        } else if (HOLDER.has(tag)) { at.p = null; const c = start(n); hold(n, c); if (textOf(c) || c.querySelector('img, video, math')) to.append(c); }
        else if (FRAME.has(tag)) {
          at.p = null;
          if (tag === 'TABLE' && (n.getAttribute('role') === 'presentation' || n.rows.length < 2 || ![...n.rows].some(r => r.cells.length > 1))) {
            for (const r of n.rows) for (const cell of r.cells) pour(cell, to, { p: null });
            continue;
          }
          const c = start(n);
          for (const part of n.children) pour({ childNodes: [part] }, c, { p: null });
          if (textOf(c) || c.querySelector('img, video, math')) to.append(c);
        } else if (INLINE.has(tag) && !n.querySelector(BLOCKS)) { const c = start(n); inline(n, c); if (c.hasChildNodes()) line().append(c); }
        else if (INLINE.has(tag) || /^inline/.test(getComputedStyle(n).display)) pour(n, to, at);
        else { at.p = null; const before = to.lastChild; pour(n, to, { p: null }); remember(n, before?.nextSibling || to.firstChild || to); }
      }
    };
    const hold = (n, c) => n.querySelector(BLOCKS) ? pour(n, c, { p: null }) : inline(n, c);
    const page = el('div', 'text');
    for (const r of roots) pour({ childNodes: [r] }, page, { p: null });
    for (const p of page.querySelectorAll('p')) if (!textOf(p) && !p.querySelector('img, math')) p.remove();
    for (const t of page.querySelectorAll('table')) { const box = el('div', 'wide'); t.replaceWith(box); box.append(t); }
    return { page, ids };
  };

  const meta = (...all) => {
    for (const n of all) { const v = document.querySelector(`meta[property="${n}"], meta[name="${n}"]`)?.content?.trim(); if (v) return v; }
    return '';
  };
  const heading = () => {
    const page = document.title.trim(), og = meta('og:title', 'twitter:title'), site = meta('og:site_name').toLowerCase();
    const heads = [...document.querySelectorAll('h1')].filter(h => seen(h) && !h.closest('nav, footer')).map(textOf)
      .filter(h => h.length > 2 && h.toLowerCase() !== site);
    const same = heads.find(h => page.includes(h) || og.includes(h));
    if (same) return same;
    if (heads.length === 1 && heads[0].length > 15) return heads[0];
    // Without the name of the site at its end.
    const whole = og || page, short = whole.replace(/\s+[|–—·»-]\s+[^|–—·»]{2,40}$/, '');
    return short.length > 12 ? short : whole;
  };
  // The large picture between the title and the text, if the text has none of its own.
  const lead = (roots, page) => {
    if ([...page.children].slice(0, 4).some(e => e.matches('img, video, figure') || e.querySelector('img, video'))) return;
    const from = roots[0].getBoundingClientRect().top;
    const near = [...document.images].filter(i => {
      const r = i.getBoundingClientRect();
      return r.width >= 380 && r.height >= 180 && r.top < from && r.top > from - 1400 && seen(i) && i.naturalWidth > 380
        && i.compareDocumentPosition(roots[0]) & Node.DOCUMENT_POSITION_FOLLOWING && !i.closest('nav, aside, footer');
    }).pop();
    if (!near) return;
    const c = el('img');
    c.src = near.currentSrc || near.src; c.alt = near.alt; c.width = near.naturalWidth; c.height = near.naturalHeight;
    page.prepend(c);
  };
  const about = (page) => {
    const by = meta('author', 'article:author', 'parsely-author') || textOf(document.querySelector('[rel=author], [itemprop=author], .byline, .author') || el('i'));
    const when = meta('article:published_time', 'date', 'parsely-pub-date') || document.querySelector('time[datetime]')?.dateTime;
    const day = when && new Date(when);
    const minutes = Math.max(1, Math.round(textOf(page).split(' ').length / 220));
    return [
      /^https?:|^$|\d\d/.test(by) || by.length > 80 ? '' : by,
      day && !isNaN(day) ? day.toLocaleDateString(say.locale, { day: 'numeric', month: 'long', year: 'numeric' }) : '',
      say.minutes.replace('{0}', minutes),
    ].filter(Boolean).join('  ·  ');
  };

  const CSS = `
    :host { all: initial; }
    dialog { position: fixed; inset: 0; width: 100%; height: 100%; max-width: none; max-height: none; margin: 0; padding: 0; border: 0;
      overflow: hidden; background: var(--ground); color: var(--ink); animation: come .18s ease-out; }
    dialog::backdrop { background: transparent; }
    @keyframes come { from { opacity: 0; transform: translateY(6px); } }
    .dark { --ground: #1a1a1c; --ink: #d6d3cd; --strong: #f3f1ec; --faint: #95928c; --line: #ffffff1c; --box: #ffffff0d; --link: #ffc29a; color-scheme: dark; }
    .sepia { --ground: #f5ecd9; --ink: #43372b; --strong: #2b2219; --faint: #86755f; --line: #5a43281f; --box: #5a432812; --link: #a04a16; color-scheme: light; }
    .light { --ground: #fcfcfb; --ink: #2c2c2e; --strong: #111113; --faint: #747478; --line: #0000001a; --box: #0000000a; --link: #1a62c4; color-scheme: light; }
    .scroll { height: 100%; overflow: auto; outline: none; scrollbar-gutter: stable both-edges; }
    .column { box-sizing: border-box; max-width: calc(var(--width) * 1px); margin: 0 auto; padding: 88px 28px 160px;
      font: calc(var(--size) * 1px)/1.68 var(--face); overflow-wrap: break-word; }
    .serif { --face: "Sitka Text", Georgia, "Times New Roman", serif; }
    .sans { --face: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; }
    h1, h2, h3, h4, h5, h6 { color: var(--strong); line-height: 1.28; text-wrap: balance; margin: 1.7em 0 .5em; }
    h1 { font-size: 1.95em; margin: 0 0 .45em; letter-spacing: -.012em; }
    h2 { font-size: 1.42em; } h3 { font-size: 1.18em; } h4, h5, h6 { font-size: 1em; }
    .site, .about { font: 13px/1.5 "Segoe UI", sans-serif; color: var(--faint); }
    .site { margin-bottom: 14px; } .about { padding-bottom: 22px; margin-bottom: 30px; border-bottom: 1px solid var(--line); }
    p { margin: 0 0 1.15em; } a { color: var(--link); text-underline-offset: .18em; text-decoration-thickness: 1px; }
    a:not(:hover) { text-decoration-color: color-mix(in srgb, currentColor 40%, transparent); }
    img, video { display: block; max-width: 100%; height: auto; margin: 1.6em auto; border-radius: 10px; }
    img.small { display: inline-block; margin: 0 .1em; vertical-align: middle; border-radius: 0; } .dark img.drawn { filter: invert(.86); }
    figure { margin: 1.8em 0; } figure img { margin: 0 auto; }
    figcaption, caption { font: .76em/1.5 "Segoe UI", sans-serif; color: var(--faint); text-align: center; margin-top: .8em; } figcaption p { margin: 0; }
    blockquote { margin: 1.5em 0; padding: .1em 0 .1em 1.2em; border-left: 3px solid var(--link); color: var(--faint); }
    ul, ol { padding-left: 1.5em; margin: 0 0 1.15em; } li { margin: .35em 0; } li p { margin: 0 0 .5em; } dt { font-weight: 600; } dd { margin: 0 0 .8em 1.4em; }
    pre { font: .8em/1.55 "Cascadia Mono", Consolas, monospace; background: var(--box); border-radius: 10px; padding: 1.1em 1.2em; overflow: auto; margin: 1.5em 0; }
    code, kbd, samp { font: .86em "Cascadia Mono", Consolas, monospace; background: var(--box); border-radius: 5px; padding: .1em .35em; }
    hr { border: 0; border-top: 1px solid var(--line); margin: 2.2em 0; } sup, sub { line-height: 0; font-size: .72em; }
    .wide { overflow: auto; margin: 1.6em 0; } table { border-collapse: collapse; font-size: .82em; line-height: 1.5; }
    th, td { border: 1px solid var(--line); padding: .5em .75em; text-align: left; vertical-align: top; } th { background: var(--box); color: var(--strong); }
    td p:last-child, th p:last-child, blockquote p:last-child { margin-bottom: 0; } mark { background: #f3cf6b55; color: inherit; }
    .film { display: block; padding: 1.1em 1.2em; margin: 1.5em 0; background: var(--box); border-radius: 10px; text-decoration: none; }
    .tools { position: absolute; top: 14px; right: 22px; display: flex; gap: 2px; padding: 5px; border-radius: 14px; z-index: 1;
      background: color-mix(in srgb, var(--ground) 88%, var(--ink)); box-shadow: 0 0 0 1px var(--line); }
    button { all: unset; box-sizing: border-box; min-width: 34px; height: 32px; padding: 0 8px; border-radius: 9px; text-align: center; cursor: pointer;
      font: 600 14px/32px "Segoe UI", sans-serif; color: var(--ink); } button:hover { background: var(--line); }
    button:focus-visible { box-shadow: 0 0 0 2px var(--link); }
    button svg { width: 17px; height: 17px; vertical-align: -3.5px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
    .dot { display: inline-block; width: 15px; height: 15px; border-radius: 50%; vertical-align: -2.5px; box-shadow: 0 0 0 1px var(--faint); }
    .dot.on { box-shadow: 0 0 0 2px var(--ground), 0 0 0 4px var(--link); } .gap { width: 1px; margin: 6px 5px; background: var(--line); }
    @media (max-width: 640px) { .column { padding: 72px 18px 120px; } .tools { right: 12px; } }`;
  const WIDTHS = [600, 720, 880, 1080], THEMES = ['dark', 'sepia', 'light'], GROUNDS = ['#1a1a1c', '#f5ecd9', '#fcfcfb'];
  const look = { size: 19, width: 720, theme: 'dark', font: 'serif' };
  const learn = text => {
    let from = {};
    try { from = JSON.parse(text) || {}; } catch { /* the first time */ }
    if (from.size >= 13 && from.size <= 34) look.size = Math.round(from.size);
    if (WIDTHS.includes(from.width)) look.width = from.width;
    if (THEMES.includes(from.theme)) look.theme = from.theme;
    if (/^(serif|sans)$/.test(from.font)) look.font = from.font;
  };

  // The words of the view, see `words` in reader.rs.
  const say = {};
  let host = null, scroll = null, dress = () => {};
  const close = () => {
    if (!host) return;
    host.remove();
    host = scroll = null;
    document.documentElement.style.removeProperty('overflow');
    removeEventListener('popstate', close);
    send(CLOSED, '');
  };
  const icon = d => {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    s.setAttribute('viewBox', '0 0 24 24'); p.setAttribute('d', d); s.append(p);
    return s;
  };
  const tools = () => {
    const bar = el('div', 'tools');
    const button = (label, face, act) => {
      const b = el('button');
      b.type = 'button'; b.title = label; b.ariaLabel = label; b.append(face);
      b.onclick = () => { act(); dress(); send(LOOK, JSON.stringify(look)); };
      bar.append(b);
      return b;
    };
    const size = by => () => { look.size = Math.min(34, Math.max(13, look.size + by)); };
    button(say.smaller, 'A−', size(-1));
    button(say.larger, 'A+', size(1));
    const face = button(say.face, 'Aa', () => { look.font = look.font === 'serif' ? 'sans' : 'serif'; });
    face.style.fontFamily = 'Georgia, serif';
    button(say.width, icon('M3 12H21M7 8L3 12L7 16M17 8L21 12L17 16'), () => { look.width = WIDTHS[(WIDTHS.indexOf(look.width) + 1) % WIDTHS.length]; });
    bar.append(el('i', 'gap'));
    const dots = THEMES.map((t, i) => {
      const dot = el('span', 'dot');
      dot.style.background = GROUNDS[i];
      button([say.dark, say.sepia, say.light][i], dot, () => { look.theme = t; });
      return dot;
    });
    bar.append(el('i', 'gap'));
    button(`${say.leave} (Esc)`, icon('M6 6L18 18M18 6L6 18'), () => {}).onclick = close;
    return [bar, () => dots.forEach((d, i) => d.classList.toggle('on', THEMES[i] === look.theme))];
  };
  const open = text => {
    let how;
    [how, say.locale, say.minutes, say.video, say.smaller, say.larger, say.face, say.width, say.dark, say.sepia, say.light, say.leave] = text.split('\n');
    learn(how);
    const roots = document.body && find();
    const title = heading();
    const made = roots && copy(roots, title);
    if (!made || textOf(made.page).length < 250) return send(NOTHING, '');
    lead(roots, made.page);
    // Again, after the page was translated.
    const at = scroll ? scroll.scrollTop / scroll.scrollHeight : 0;
    if (host) host.remove();
    host = el('aero-reader');
    const root = host.attachShadow({ mode: 'closed' });
    const css = new CSSStyleSheet();
    css.replaceSync(CSS);
    root.adoptedStyleSheets = [css];
    const box = el('dialog'), column = el('div', 'column');
    scroll = el('div', 'scroll');
    scroll.tabIndex = -1;
    column.lang = document.documentElement.lang;
    column.dir = getComputedStyle(roots[0]).direction;
    column.append(el('div', 'site', meta('og:site_name') || location.hostname.replace(/^www\./, '')), el('h1', '', title), el('div', 'about', about(made.page)), made.page);
    scroll.append(column);
    const [bar, mark] = tools();
    dress = () => {
      box.className = `${look.theme} ${look.font}`;
      box.style.setProperty('--size', look.size);
      box.style.setProperty('--width', look.width);
      mark();
    };
    dress();
    box.append(bar, scroll);
    root.append(box);
    box.addEventListener('cancel', e => { e.preventDefault(); close(); });
    // The page has shortcuts of its own.
    for (const kind of ['keydown', 'keyup', 'keypress']) box.addEventListener(kind, e => e.stopPropagation());
    box.addEventListener('click', e => {
      const a = e.target.closest?.('a[href]');
      if (!a || !a.hash || a.href.split('#')[0] !== location.href.split('#')[0]) return;
      e.preventDefault();
      made.ids.get(decodeURIComponent(a.hash.slice(1)))?.scrollIntoView({ block: 'center' });
    });
    document.documentElement.append(host);
    document.documentElement.style.setProperty('overflow', 'hidden', 'important');
    addEventListener('popstate', close);
    box.showModal();
    scroll.focus();
    if (at) scroll.scrollTop = at * scroll.scrollHeight;
    send(OPENED, '');
  };
  const state = () => host ? OPENED : probe() ? POSSIBLE : 0;
  // Pages that build themselves, or change without loading.
  let late = 0;
  const again = wait => { clearTimeout(late); late = setTimeout(() => send(state(), ''), wait); };
  window.navigation?.addEventListener('navigatesuccess', () => again(1500));
  return {
    probe() { const now = state(); if (!now) again(2500); return now; },
    open, close,
  };
})
