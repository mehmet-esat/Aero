// Behind pages without a background there is always white, also behind dark
// ones, whose text is white too. Those get the dark canvas Chrome gives them.
(() => {
  const bare = e => {
    const s = getComputedStyle(e);
    return s.backgroundImage === 'none' && s.backgroundColor === 'rgba(0, 0, 0, 0)';
  };
  let sheet;
  const look = () => {
    const root = document.documentElement, body = document.body;
    if (sheet) sheet.disabled = true;
    if (!root || !bare(root) || body && !bare(body)) return;
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheet.replaceSync(':where(html) { background-color: light-dark(transparent, Canvas) }');
      document.adoptedStyleSheets.push(sheet);
    }
    sheet.disabled = false;
  };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', look, { once: true });
  else look();
  addEventListener('load', look, { once: true });
})();
