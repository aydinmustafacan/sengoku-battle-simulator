#!/usr/bin/env python3
"""Builds assets/textures/ground_*.ktx2 from CC0 scans on polyhaven.com.

    python3 tools/textures/build_ground.py [CACHE_DIR]

Needs numpy and Pillow. The scans are downloaded once into CACHE_DIR
(default target/polyhaven) and checked against the site's own checksums.

ground_color: RGB = colour, A = height within the material (for blending).
ground_normal: RG = tangent-space normal, x east and y north.
"""
import hashlib
import json
import sys
import urllib.request
from pathlib import Path

import numpy as np
from PIL import Image

from bcn import BC3_SRGB, BC5_UNORM, bc3, bc5, ktx2

SIZE = 1024
# In the order of the layer constants in ground.wesl. The colour is the
# (linear) mean that the scan is balanced to, so that the materials suit each
# other and the light; the last number keeps that much of the scan's contrast.
LAYERS = [
    ("leafy_grass", (0.118, 0.142, 0.046), 0.85),
    ("forrest_ground_01", (0.235, 0.195, 0.090), 0.90),
    ("dirt_floor", (0.200, 0.142, 0.085), 1.00),
    ("brown_mud_02", (0.098, 0.072, 0.047), 1.00),
    ("forest_leaves_02", (0.085, 0.073, 0.036), 1.00),
    ("rocks_ground_02", (0.185, 0.160, 0.120), 1.00),
]
ROOT = Path(__file__).resolve().parents[2]


def fetch(url, path=None, md5=None):
    if path and path.exists():
        return path.read_bytes()
    request = urllib.request.Request(url, headers={"User-Agent": "asset-fetch/1.0"})
    data = urllib.request.urlopen(request, timeout=60).read()
    if md5 and hashlib.md5(data).hexdigest() != md5:
        sys.exit(f"{url}: wrong checksum")
    if path:
        path.write_bytes(data)
    return data


def scan(name, cache):
    maps = {"Diffuse": "diff", "nor_gl": "nor", "Displacement": "disp"}
    if not all((cache / f"{name}_{m}.jpg").exists() for m in maps.values()):
        files = json.loads(fetch(f"https://api.polyhaven.com/files/{name}"))
        for key, m in maps.items():
            f = files[key]["1k"]["jpg"]
            fetch(f["url"], cache / f"{name}_{m}.jpg", f["md5"])
    load = lambda m, mode: np.asarray(Image.open(cache / f"{name}_{m}.jpg").convert(mode).resize((SIZE, SIZE)), np.float64) / 255
    return load("diff", "RGB"), load("nor", "RGB"), load("disp", "L")


def to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def to_srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def halve(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def blurred(a, radius):
    """Wrapping blur, through the frequency domain."""
    f = np.fft.fftfreq(SIZE) * SIZE
    k = np.exp(-((f[:, None] ** 2 + f[None] ** 2) * (np.pi * radius / SIZE) ** 2))
    return np.fft.ifft2(np.fft.fft2(a, axes=(0, 1)) * (k[..., None] if a.ndim == 3 else k), axes=(0, 1)).real


def main():
    cache = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/polyhaven"
    cache.mkdir(parents=True, exist_ok=True)
    out = ROOT / "assets/textures"
    out.mkdir(parents=True, exist_ok=True)
    levels = SIZE.bit_length()
    colors, normals = [b""] * levels, [b""] * levels
    for name, target, contrast in LAYERS:
        diff, nor, disp = scan(name, cache)
        lin = to_linear(diff)
        # Even out large patches: they are what gives the tiling away.
        large = blurred(lin, SIZE / 5)
        lin = np.clip(lin * (lin.mean((0, 1)) / np.maximum(large, 1e-3)) ** 0.8, 0, 1)
        lin = np.clip(lin / lin.mean((0, 1)), 0, None) ** contrast
        lin = np.clip(lin / lin.mean((0, 1)) * target, 0, 1)
        lo, hi = np.percentile(disp, [2, 98])
        height = np.clip((disp - lo) / (hi - lo), 0, 1)
        # Images start at the top; the ground's v runs north, so flip.
        color = np.dstack([lin, height])[::-1]
        n = nor[::-1] * 2 - 1
        for k in range(levels):
            c = np.dstack([to_srgb(color[..., :3]), color[..., 3]]) * 255
            unit = n / np.maximum(np.linalg.norm(n, axis=2, keepdims=True), 1e-6)
            colors[k] += bc3(c)
            normals[k] += bc5((unit[..., :2] * 0.5 + 0.5) * 255)
            if k + 1 < levels:
                color, n = halve(color), halve(n)
        print(name, "done")
    ktx2(out / "ground_color.ktx2", BC3_SRGB, SIZE, colors, len(LAYERS))
    ktx2(out / "ground_normal.ktx2", BC5_UNORM, SIZE, normals, len(LAYERS))


if __name__ == "__main__":
    main()
