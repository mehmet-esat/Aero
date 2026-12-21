# Builds preview.html with the SVGs inlined (the preview pane cannot load local files).
import base64, pathlib
here = pathlib.Path(__file__).parent
marks = [("Yörünge", "mark-yorunge.svg"), ("Ufuk", "mark-ufuk.svg"), ("Kanat", "mark-kanat.svg")]
uri = lambda f: "data:image/svg+xml;base64," + base64.b64encode((here / f).read_bytes()).decode()
rows = []
for light in (False, True):
    for name, f in marks:
        cells = [f"<h3>{name}</h3>"]
        for s in (128, 48, 32, 24, 16):
            cells.append(f'<div class="tile" style="width:{s}px;height:{s}px;border-radius:{s*0.22:.1f}px"><img src="{uri(f)}" width="{s*0.74:.1f}"></div>')
        if not light:
            cells.append(f'<img src="{uri(f)}" width="24"><div class="word"><img src="{uri(f)}" width="46">Aero</div>')
        rows.append(f'<div class="row{" light" if light else ""}">{"".join(cells)}</div>')
html = (here / "preview.html").read_text(encoding="utf-8").split("<body>")[0]
(here / "preview.html").write_text(html + "<body>" + "".join(rows), encoding="utf-8")
