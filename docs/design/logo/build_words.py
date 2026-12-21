# Draws the "aero" wordmark variants as stroked geometric letters and builds
# words-preview.html over the real new-tab background.
import base64, math, pathlib
here = pathlib.Path(__file__).parent
FG = "#fff7ef"

def lower(sw, gap):
    """Geometric lowercase 'aero'. x-height 40 (y 10..50), stroke width sw."""
    r = 20 - sw / 2
    cy = 30
    parts, x = [], 0.0
    # a: bowl + right stem
    cx = x + 20
    parts.append(f'<circle cx="{cx}" cy="{cy}" r="{r}"/>')
    parts.append(f'<path d="M{cx + r} {10 + sw/2}V50"/>')
    x += 40 + gap
    # e: open bowl + bar
    cx = x + 20
    a = math.radians(42)
    ex, ey = cx + r * math.cos(a), cy + r * math.sin(a)
    parts.append(f'<path d="M{cx - r} {cy}H{cx + r}A{r} {r} 0 1 0 {ex:.2f} {ey:.2f}"/>')
    x += 40 + gap
    # r: stem + shoulder
    sx = x + sw / 2
    parts.append(f'<path d="M{sx} {10 + sw/2}V50M{sx} {cy + 2}A{r} {r} 0 0 1 {sx + r - 1} {10 + sw/2}"/>')
    x += sw + r + gap - 2
    # o
    cx = x + 20
    parts.append(f'<circle cx="{cx}" cy="{cy}" r="{r}"/>')
    w = x + 40
    body = "".join(parts)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 8 {w + 2:.1f} 44">'
            f'<g fill="none" stroke="{FG}" stroke-width="{sw}" stroke-linecap="round">{body}</g></svg>')

def upper(sw, gap):
    """Wide uppercase 'AERO', cap height 40; the A has no crossbar (echoes the mark)."""
    t, b = 10 + sw / 2, 50 - sw / 2
    parts, x = [], 0.0
    parts.append(f'<path d="M{x} {b}L{x + 19} {t}L{x + 38} {b}"/>'); x += 38 + gap
    parts.append(f'<path d="M{x + 30} {t}H{x}V{b}H{x + 30}M{x} 30H{x + 25}"/>'); x += 30 + gap
    parts.append(f'<path d="M{x} {b}V{t}H{x + 18}A10.5 10.5 0 0 1 {x + 18} {t + 21}H{x}M{x + 16} {t + 21}L{x + 31} {b}"/>'); x += 31 + gap
    r = 20 - sw / 2
    parts.append(f'<circle cx="{x + 20}" cy="30" r="{r}"/>'); w = x + 40
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 8 {w + 4:.1f} 44">'
            f'<g fill="none" stroke="{FG}" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round">{"".join(parts)}</g></svg>')

variants = {
    "word-lower-regular.svg": lower(5.6, 9),
    "word-lower-light.svg": lower(3.6, 12),
    "word-upper-light.svg": upper(3.2, 17),
}
for f, s in variants.items():
    (here / f).write_text(s)

uri = lambda b, m: f"data:{m};base64," + base64.b64encode(b).decode()
mark = uri((here / "mark-kanat.svg").read_bytes(), "image/svg+xml")
bg = uri((here / "../../../crates/aero-app/assets/newtab-orbit.jpg").resolve().read_bytes(), "image/jpeg")
rows = ['<div class="row"><img class="m" src="%s"><span class="seg">Aero</span><small>şimdiki (Segoe UI Semibold)</small></div>' % mark]
for f, s in variants.items():
    rows.append(f'<div class="row"><img class="m" src="{mark}"><img class="w" src="{uri(s.encode(), "image/svg+xml")}"><small>{f}</small></div>')
(here / "words-preview.html").write_text(f'''<!doctype html><meta charset="utf-8"><title>Aero yazı</title>
<style>body{{margin:0;background:#09090b url({bg}) center/cover;min-height:100vh;color:#bbb;font:12px "Segoe UI";padding:30px}}
.row{{display:flex;align-items:center;gap:16px;height:120px;margin-bottom:10px;padding-left:40px}}
.m{{width:61px;height:61px}}.w{{height:50px}}.seg{{font:600 66px "Segoe UI";color:#fff7ef}}small{{margin-left:30px;opacity:.6}}</style>
<body>{"".join(rows)}''', encoding="utf-8")
print("ok")
