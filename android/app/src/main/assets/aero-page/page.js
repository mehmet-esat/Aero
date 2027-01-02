// GeckoView does not say which icon a page has, so the page is asked.
const icons = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')]
  .map((l) => ({ url: l.href, size: parseInt(l.sizes?.value) || (l.rel === "icon" ? 16 : 180), svg: /svg/.test(l.type + l.href) }))
  .filter((i) => /^https?:/.test(i.url));
browser.runtime.sendNativeMessage("aero", { page: location.href, icons });
