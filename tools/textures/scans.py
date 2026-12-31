"""Fetches CC0 scans of bark, twigs and leaves from polyhaven.com.

They are downloaded once into target/polyhaven and checked against the site's
own checksums. Works in Blender, which has no Pillow, and outside of it.
"""
import hashlib
import json
import sys
import urllib.request
from pathlib import Path

import numpy as np

CACHE = Path(__file__).resolve().parents[2] / "target/polyhaven"


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "asset-fetch/1.0"})
    return urllib.request.urlopen(request, timeout=60).read()


def pixels(path):
    """(h, w, 3) in 0..1 as stored, first row on top."""
    try:
        import bpy
    except ImportError:
        from PIL import Image

        return np.asarray(Image.open(path).convert("RGB"), np.float32) / 255
    img = bpy.data.images.load(str(path))
    img.colorspace_settings.name = "Non-Color"
    w, h = img.size
    out = np.empty(w * h * img.channels, np.float32)
    img.pixels.foreach_get(out)
    bpy.data.images.remove(img)
    return out.reshape(h, w, -1)[::-1, :, :3].copy()


def scan(name, maps, size="1k"):
    """The maps of an asset, by their names on the site."""
    CACHE.mkdir(parents=True, exist_ok=True)
    paths = [CACHE / f"{name}_{m}_{size}.jpg" for m in maps]
    if not all(p.exists() for p in paths):
        files = json.loads(fetch(f"https://api.polyhaven.com/files/{name}"))
        for m, path in zip(maps, paths):
            f = files[m][size]["jpg"]
            data = fetch(f["url"])
            if hashlib.md5(data).hexdigest() != f["md5"]:
                sys.exit(f"{f['url']}: wrong checksum")
            path.write_bytes(data)
    return [pixels(p) for p in paths]
