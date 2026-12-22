"""Draws the new-tab pictures of docs/design/Rota-v2.html (its canvas and CSS filters).
Needs numpy and Pillow: python scripts/backdrops.py [copper blue orbit]"""
import math
import sys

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


def hue_rotate(img, degrees):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    luma = np.array([[0.213, 0.715, 0.072]] * 3)
    m = luma + c * (np.eye(3) - luma)
    m += s * np.array([[-0.213, -0.715, 0.928], [0.143, 0.140, -0.283], [-0.787, 0.715, 0.072]])
    return (img @ m.T).clip(0, 255)


def sepia(img, amount):
    full = np.array([[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]])
    return (img @ (full * amount + np.eye(3) * (1 - amount)).T).clip(0, 255)


THEMES = {
    "orbit": lambda i: i,
    "copper": lambda i: hue_rotate(sepia(i, 0.48), -30),
    "blue": lambda i: hue_rotate(i, 205),
}
base = orbit()
for name in sys.argv[1:] or THEMES:
    out = Image.fromarray(THEMES[name](base).round().astype("uint8"))
    out.save(f"crates/aero-app/assets/newtab-{name}.jpg", quality=90, subsampling=0)
