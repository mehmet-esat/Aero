# Reading view

- `aero-engine/src/reader.js` runs in the page, `reader.rs` carries its messages. The
  way is that of the translation: process messages, and a `send` function that only our
  script holds, so a page can neither open the view nor hear of it.
- The text is copied into a `<dialog>` in a closed shadow root that hangs beside
  `<body>`. The top layer keeps it above everything, the page's styles do not reach in,
  and nothing of the page itself is changed. The styles are a constructed style sheet:
  a page's CSP forbids `<style>`, but not that.
- Which part is the text: paragraphs give points to what they lie in, links take them
  away (the idea of Arc90's Readability; the code is our own). `beside` names what is
  never text. A box that holds `main` or an `h1` counts as text whatever its name is:
  MDN calls the box around everything `layout__2-sidebars-inline`.
- `probe` decides whether the button shows. It runs after loading, once more 2.5 s
  later if nothing was found, and after a page changes its address without loading.
- How it looks is one string that only `reader.js` understands. It comes from the
  page's process, so Aero gives it back as it is and `learn` checks each value.
- After a translation the view is built anew from the translated page and keeps its
  place.

Tried on 2026-12-23: Wikipedia (Turkish and English, formulas too), BBC Türkçe, NTV,
Webtekno, Evrim Ağacı, The Guardian, MDN, Stack Overflow, GitHub, Rust Blog,
paulgraham.com.
