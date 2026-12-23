"""Fetches the photos offered as new-tab pictures, and makes small versions for the
chooser. Needs numpy and Pillow: python scripts/photos.py [name ...]
Sources and photographers are listed in crates/aero-app/assets/PHOTOS.md."""
import json
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO

import numpy as np
from PIL import Image, ImageOps

ASSETS = "crates/aero-app/assets"
SIZE = (2560, 1440)
# A number is an Unsplash photo as numbered by picsum.photos, the rest are NASA ids.
PHOTOS = {
    "glacier": "327", "lake": "434", "valley": "450", "tree": "477", "forest": "353",
    "bamboo": "666", "waterfall": "509", "bay": "218", "desert": "184", "sunset": "499",
    "bridge": "249", "village": "397", "nebula": "carina_nebula", "earth": "iss040e089021",
}


def get(url):
    req = urllib.request.Request(url.replace("http:", "https:").replace(" ", "%20"), headers={"User-Agent": "wallpapers/1.0"})
    return urllib.request.urlopen(req, timeout=60).read()


def readable(pic):
    """Darkens the middle of bright pictures: the white clock stands there."""
    img = np.asarray(pic).astype(np.float32)
    h, w = img.shape[:2]
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    middle = np.exp(-(((x / w - 0.5) / 0.30) ** 2) - ((y / h - 0.42) / 0.30) ** 2)
    light = img @ np.array([0.213, 0.715, 0.072], np.float32)
    # The brightest quarter counts, not the average: half a cloud is enough to hide a digit.
    box = light[int(0.25 * h) : int(0.55 * h), int(0.33 * w) : int(0.67 * w)]
    keep = min(1.0, 112 / float(np.percentile(box, 75)))
    img *= (1 - (1 - keep) * (0.45 + 0.55 * middle))[..., None]
    return Image.fromarray(img.clip(0, 255).astype("uint8"))


def fetch(name):
    key = PHOTOS[name]
    if key.isdigit():
        data = get(f"https://picsum.photos/id/{key}/{SIZE[0]}/{SIZE[1]}.jpg")
    else:
        files = [f["href"] for f in json.loads(get(f"https://images-api.nasa.gov/asset/{key}"))["collection"]["items"]]
        data = get(next(f for size in ("~orig.jpg", "~large.jpg") for f in files if f.endswith(size)))
    pic = readable(ImageOps.fit(Image.open(BytesIO(data)).convert("RGB"), SIZE, Image.LANCZOS))
    pic.save(f"{ASSETS}/newtab-{name}.jpg", quality=84, optimize=True)
    pic.crop((80, 0, 2480, 1440)).resize((220, 132), Image.LANCZOS).save(f"{ASSETS}/thumb-{name}.jpg", quality=88)
    return name


if __name__ == "__main__":
    with ThreadPoolExecutor(4) as pool:
        print(*pool.map(fetch, sys.argv[1:] or PHOTOS))
