"""Draws the new-tab picture "Yörünge" of docs/design/Rota-v2.html (its canvas).
Needs numpy and Pillow: python scripts/backdrops.py"""
import numpy as np
from PIL import Image, ImageDraw

W, H = 2000, 1200


def orbit():
    rng = np.random.default_rng(35)
    y, x = np.mgrid[0:H, 0:W].astype(float)
    t = x / W
    edge = 908 + 565 * (t - 0.53) ** 2 - 85 * t
    light = 0.13 + 0.87 * np.exp(-(((t - 0.68) * 4.5) ** 2))
    d = edge - y
    above = np.exp(-d.clip(0) / 112) * 0.59 + np.exp(-d.clip(0) / 24) * 0.48 + np.exp(-d.clip(0) / 4) * 0.75
    below = np.exp(d.clip(None, 0) / 14) * 0.44 + np.exp(d.clip(None, 0) / 60) * 0.12
    haze = np.exp(-np.abs(d) / 285) * light
    v = np.where(d > 0, above, below) * (0.5 + light) + haze * 0.14
    noise = (rng.random((H, W)) - 0.5) * 9
    hot = (v - 1).clip(0)
    rgb = [10 + v * 235 + haze * 40, 10 + v * (70 + 90 * light) + hot * 90, 14 + v * (28 + 36 * light) + hot * 110]
    img = np.stack([(c + noise).clip(0, 255) for c in rgb], -1)

    # The stars, drawn four times as large and scaled down for soft edges.
    stars = Image.new("L", (W * 4, H * 4))
    draw = ImageDraw.Draw(stars)
    for sx, sy, a, s in rng.random((1550, 4)):
        sx, sy, r = sx * W, sy * H, 0.25 + s**4 * 1.35
        if sy <= 908 + 565 * (sx / W - 0.53) ** 2 - 85 * sx / W - 5:
            draw.ellipse([4 * (sx - r), 4 * (sy - r), 4 * (sx + r), 4 * (sy + r)], fill=int(a * 0.52 * 255))
    alpha = np.asarray(stars.resize((W, H), Image.BOX)).astype(float)[..., None] / 255
    return img * (1 - alpha) + np.array([255, 232, 215]) * alpha


Image.fromarray(orbit().round().astype("uint8")).save("crates/aero-app/assets/newtab-orbit.jpg", quality=90, subsampling=0)
