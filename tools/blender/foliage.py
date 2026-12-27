"""Paints the atlas of leaves, bark and stone, and of what houses are made of.

foliage.ktx2: RGB = colour, A = where there is leaf. Leaves are painted for a
middling green; the game tints each plant.
"""
import numpy as np

from atlas import noise, smooth

W, H = 1024, 1024
# Left, top, width, height in texels.
REGIONS = {
    "cedar": (0, 0, 256, 256),
    "pine": (256, 0, 256, 256),
    "leaves": (512, 0, 256, 256),
    "reeds": (768, 0, 256, 256),
    "bark": (0, 256, 256, 256),
    "pine_bark": (256, 256, 256, 256),
    "rock": (512, 256, 256, 256),
    # Foliage seen from so far that no gaps show, for the inside of crowns.
    "dense": (768, 256, 256, 256),
    "blossom": (0, 512, 256, 256),
    "bamboo": (256, 512, 256, 256),
    # Buildings and other works of men.
    "thatch": (512, 512, 256, 256),
    "planks": (768, 512, 256, 256),
    "tiles": (0, 768, 256, 256),
    "plaster": (256, 768, 256, 128),
    "vermilion": (256, 896, 128, 128),
    "stone": (384, 896, 128, 128),
    "cloth": (512, 768, 256, 128),
    "stars": (512, 896, 128, 128),
    "coins": (640, 896, 128, 128),
    "culm": (768, 768, 128, 128),
    "beam": (896, 768, 128, 128),
    "shoji": (768, 896, 128, 128),
    "dark": (896, 896, 128, 128),
}
# Regions with holes; the others are solid.
CUT = ("cedar", "pine", "leaves", "reeds", "blossom", "bamboo", "stars", "coins")


class Sheet:
    """Leaves painted one over the other. x runs right and y up, both 0..1."""

    def __init__(self, n=256, seed=1, ground=(0.10, 0.15, 0.05)):
        self.n, self.rng = n, np.random.default_rng(seed)
        self.color, self.alpha = np.ones((n, n, 3)) * ground, np.zeros((n, n))

    def leaf(self, x, y, angle, length, width, color, vein=0.0, tip=1.0):
        """A pointed leaf from (x, y) along `angle`; `tip` < 1 moves its widest place back."""
        n = self.n
        c, s = np.cos(angle), np.sin(angle)
        r = length + width
        x0, x1 = int(max((x - r) * n, 0)), int(min((x + r) * n + 2, n))
        y0, y1 = int(max((1 - y - r) * n, 0)), int(min((1 - y + r) * n + 2, n))
        if x0 >= x1 or y0 >= y1:
            return
        py, px = np.mgrid[y0:y1, x0:x1]
        dx, dy = (px + 0.5) / n - x, 1 - (py + 0.5) / n - y
        u, v = (dx * c + dy * s) / length, (-dx * s + dy * c) / width
        shape = np.sin(np.pi * np.clip(u, 0, 1) ** tip) ** 0.75
        edge = (shape - np.abs(v) * 2) * width / 2 * n
        a = np.clip(edge + 0.6, 0, 1) * ((u > 0) & (u < 1))
        lit = (0.78 + 0.35 * np.clip(u, 0, 1) + 0.18 * np.clip(v * 2, -1, 1)) * (1 - vein * np.exp(-((v / 0.08) ** 2)))
        box = np.s_[y0:y1, x0:x1]
        self.color[box] = self.color[box] * (1 - a[..., None]) + np.asarray(color) * lit[..., None] * a[..., None]
        self.alpha[box] = np.maximum(self.alpha[box], a)


def shaded(rng, color, spread):
    return np.asarray(color) * (1 + spread * (rng.random() - 0.5)) * (1 + 0.12 * (rng.random(3) - 0.5))


WOOD = (0.20, 0.13, 0.08)


def cedar():
    """A drooping bough: thick rope-like twigs of short needles."""
    s = Sheet(seed=3)
    s.leaf(0.5, 0.0, np.pi / 2, 0.95, 0.03, WOOD)
    twigs = []
    for k in range(17):
        t = k / 16
        for side in (1, -1):
            twigs.append((0.5, 0.03 + 0.80 * t, np.pi / 2 - side * (0.95 - 0.45 * t), 0.44 * (1 - 0.55 * t) * s.rng.uniform(0.8, 1.1)))
    twigs.append((0.5, 0.78, np.pi / 2, 0.2))
    s.rng.shuffle(twigs)
    for x, y, a, length in twigs:
        for i in range(int(length * 95)):
            f = i / (length * 95)
            bend = a + 0.25 * f * np.sign(np.pi / 2 - a)
            px, py = x + np.cos(bend) * length * f, y + np.sin(bend) * length * f
            for side in (1, -1):
                s.leaf(px, py, bend + side * s.rng.uniform(0.4, 0.8), 0.052 * (1.1 - 0.5 * f), 0.013, shaded(s.rng, np.array((0.155, 0.225, 0.095)) * (0.65 + 0.6 * f), 0.4))
    return s


def pine():
    """Tufts of long needles, spread like fans."""
    s = Sheet(seed=5)
    for k in range(30):
        a, r = s.rng.uniform(0, 2 * np.pi), 0.34 * np.sqrt(s.rng.random())
        cx, cy = 0.5 + np.cos(a) * r, 0.5 + np.sin(a) * r
        out = np.arctan2(cy - 0.5, cx - 0.5)
        lift = 0.65 + 0.45 * k / 29
        for _ in range(46):
            s.leaf(cx, cy, out + s.rng.normal(0, 1.0), s.rng.uniform(0.10, 0.17), 0.0085, shaded(s.rng, np.array((0.165, 0.235, 0.105)) * lift, 0.45))
    return s


def leaves():
    """A spray of small broad leaves."""
    s = Sheet(seed=7)
    for k in range(9):
        a = k / 9 * 2 * np.pi
        s.leaf(0.5, 0.5, a, 0.36, 0.014, WOOD)
    for k in range(330):
        a, r = s.rng.uniform(0, 2 * np.pi), 0.40 * s.rng.random() ** 0.6
        x, y = 0.5 + np.cos(a) * r, 0.5 + np.sin(a) * r
        lift = 0.55 + 0.55 * k / 329
        size = s.rng.uniform(0.055, 0.085)
        s.leaf(x, y, a + s.rng.normal(0, 0.9), size, size * 0.52, shaded(s.rng, np.array((0.225, 0.285, 0.095)) * lift, 0.4), vein=0.2, tip=0.85)
    return s


def reeds():
    """Tall grass on a river bank, some of it with plumes."""
    s = Sheet(seed=9)
    for k in range(120):
        x = 0.5 + s.rng.normal(0, 0.11)
        lean = np.pi / 2 - (x - 0.5) * 1.5 + s.rng.normal(0, 0.10)
        dry = s.rng.random() < 0.35
        color = (0.43, 0.36, 0.17) if dry else (0.21, 0.27, 0.095)
        s.leaf(x, -0.02, lean, s.rng.uniform(0.45, 0.88), 0.016, shaded(s.rng, color, 0.5), tip=0.5)
    for k in range(9):
        x = 0.5 + s.rng.normal(0, 0.12)
        lean = np.pi / 2 - (x - 0.5) * 1.2
        length = s.rng.uniform(0.68, 0.78)
        s.leaf(x, 0, lean, length, 0.008, (0.42, 0.36, 0.2), tip=0.3)
        s.leaf(x + np.cos(lean) * length * 0.9, np.sin(lean) * length * 0.9, lean + 0.1, 0.17, 0.036, (0.62, 0.55, 0.42))
    return s


def blossom():
    """Cherry blossom: clouds of five-petalled flowers with a few red buds."""
    s = Sheet(seed=13, ground=(0.40, 0.28, 0.29))
    for k in range(7):
        s.leaf(0.5, 0.5, k / 7 * 2 * np.pi + 0.3, 0.38, 0.016, (0.17, 0.10, 0.09))
    for k in range(210):
        a, r = s.rng.uniform(0, 2 * np.pi), 0.41 * s.rng.random() ** 0.6
        x, y = 0.5 + np.cos(a) * r, 0.5 + np.sin(a) * r
        lift, turn, size = 0.72 + 0.30 * k / 209, s.rng.uniform(0, 6.3), s.rng.uniform(0.026, 0.038)
        color = shaded(s.rng, np.array((0.60, 0.465, 0.485)) * lift, 0.14)
        for petal in range(5):
            s.leaf(x, y, turn + petal * 1.257, size, size * 0.95, color, tip=1.5)
        if k % 6 == 0:
            s.leaf(x, y, turn, 0.022, 0.014, (0.36, 0.13, 0.14))
    return s


def bamboo():
    """Sprays of long, narrow, hanging leaves."""
    s = Sheet(seed=15)
    for k in range(7):
        s.leaf(0.5, 0.5, k / 7 * 2 * np.pi, 0.42, 0.010, (0.22, 0.24, 0.10))
    for k in range(240):
        a, r = s.rng.uniform(0, 2 * np.pi), 0.36 * s.rng.random() ** 0.55
        x, y = 0.5 + np.cos(a) * r, 0.5 + np.sin(a) * r
        lift = 0.60 + 0.55 * k / 239
        s.leaf(x, y, a + s.rng.normal(0, 0.55), s.rng.uniform(0.09, 0.14), 0.021, shaded(s.rng, np.array((0.25, 0.295, 0.105)) * lift, 0.35), vein=0.15, tip=0.7)
    return s


def mark(name):
    """A clan's crest, cut out and tinted by the game. As in symbols.rs."""
    s = Sheet(128, ground=(0.62, 0.62, 0.62))
    y, x = np.mgrid[0:128, 0:128]
    x, y = (x + 0.5) / 128, 1 - (y + 0.5) / 128
    a = np.zeros((128, 128))
    if name == "stars":
        for k in range(3):
            t = 2 * np.pi * (0.25 + k / 3)
            a = np.maximum(a, 1 - smooth(0.180, 0.198, np.hypot(x - 0.5 - np.cos(t) * 0.25, y - 0.45 - np.sin(t) * 0.25)))
    else:
        for k in range(6):
            dx, dy = x - 0.20 - 0.30 * (k % 3), y - 0.34 - 0.32 * (k // 3)
            a = np.maximum(a, (1 - smooth(0.118, 0.134, np.hypot(dx, dy))) * smooth(0.034, 0.048, np.maximum(abs(dx), abs(dy))))
    s.alpha = a
    return s


def thatch():
    """Bundles of straw in courses, v up the roof."""
    n = 256
    v = 1 - (np.arange(n) + 0.5)[:, None] / n
    straw = noise(n, n, (10, 120), 61) * 0.6 + noise(n, n, (20, 200), 62) * 0.4
    course = (v * 7 + 0.25 * noise(n, n, (3, 26), 63)) % 1
    c = opaque((0.36, 0.295, 0.20), np.clip((straw - 0.5) * 2 + 0.5, 0, 1), 0.7) * (0.70 + 0.36 * smooth(0, 0.30, course))[..., None]
    moss = smooth(0.58, 0.75, noise(n, n, (7, 7), 64) * 0.7 + noise(n, n, (40, 40), 65) * 0.3)
    return c * (1 - 0.45 * moss[..., None]) + np.array((0.17, 0.20, 0.09)) * 0.45 * moss[..., None]


def planks(n=256, boards=9, color=(0.27, 0.205, 0.15), seed=71):
    u = ((np.arange(n) + 0.5) / n)[None] * np.ones((n, 1))
    grain = noise(n, n, (5, 70), seed) * 0.6 + noise(n, n, (12, 140), seed + 1) * 0.4
    each = np.random.default_rng(seed).uniform(0.78, 1.18, boards + 1)[(u * boards).astype(int)]
    gap = smooth(0.5, 0.455, abs((u * boards) % 1 - 0.5))
    return opaque(color, grain, 0.8) * (each * (0.25 + 0.75 * gap))[..., None]


def tiles():
    """Grey half-round tiles in columns, v up the roof."""
    n = 256
    y, x = np.mgrid[0:n, 0:n]
    u, v = (x + 0.5) / n, 1 - (y + 0.5) / n
    round_ = np.sqrt(np.clip(1 - (((u * 14) % 1 - 0.5) * 2) ** 2, 0, 1))
    row = (v * 10) % 1
    f = (0.45 + 0.65 * round_) * (0.62 + 0.42 * smooth(0, 0.25, row))
    return np.array((0.225, 0.235, 0.25)) * (f * (0.80 + 0.4 * noise(n, n, (10, 14), 81)))[..., None]


def plaster():
    """Clay walls between dark posts and rails."""
    h, w = 128, 256
    y, x = np.mgrid[0:h, 0:w]
    u, v = (x + 0.5) / w, 1 - (y + 0.5) / h
    c = opaque((0.60, 0.53, 0.41), noise(h, w, (8, 16), 91) * 0.5 + noise(h, w, (30, 60), 92) * 0.5, 0.35)
    c = c * (0.72 + 0.28 * smooth(0.0, 0.35, v))[..., None]
    post = np.minimum(abs((u * 4 + 0.5) % 1 - 0.5) / 4 * w, abs((v * 2 + 0.5) % 1 - 0.5) / 2 * h)
    wood = 1 - smooth(4.0, 5.2, post)
    return c * (1 - wood[..., None]) + np.array((0.15, 0.105, 0.075)) * wood[..., None]


def shoji():
    n = 128
    y, x = np.mgrid[0:n, 0:n]
    u, v = (x + 0.5) / n, 1 - (y + 0.5) / n
    bar = np.minimum(abs((u * 4 + 0.5) % 1 - 0.5) / 4, abs((v * 5 + 0.5) % 1 - 0.5) / 5) * n
    wood = 1 - smooth(1.4, 2.4, bar)
    c = opaque((0.72, 0.68, 0.57), noise(n, n, (6, 6), 95), 0.25)
    return c * (1 - wood[..., None]) + np.array((0.16, 0.11, 0.08)) * wood[..., None]


def culm():
    """A bamboo stem, v along it."""
    n = 128
    v = 1 - (np.arange(n) + 0.5)[:, None] / n
    knot = abs((v * 4) % 1 - 0.5)
    c = opaque((0.30, 0.33, 0.13), noise(n, n, (6, 12), 97), 0.4) * (0.62 + 0.38 * smooth(0.0, 0.05, 0.5 - knot))[..., None]
    return c + (0.10 * smooth(0.40, 0.46, knot) * smooth(0.495, 0.47, knot))[..., None]


def cloth():
    h, w = 128, 256
    f = noise(h, w, (3, 22), 99) * 0.6 + noise(h, w, (6, 50), 98) * 0.4
    return opaque((0.68, 0.66, 0.60), f, 0.45)


def flat(color, seed, contrast=0.4, cells=9):
    return opaque(color, noise(128, 128, (cells, cells), seed) * 0.6 + noise(128, 128, (cells * 4, cells * 4), seed + 1) * 0.4, contrast)


def opaque(color, height, contrast):
    h = np.clip(height, 0, 1)
    return np.asarray(color) * (1 - contrast / 2 + contrast * h)[..., None]


def bark(color, across, seed, plates=False):
    n = 256
    # Tiles both ways: the sum of a pattern and its mirror image.
    f = noise(n, n, (4 if not plates else 9, across), seed) * 0.6 + noise(n, n, (14, across * 2), seed + 1) * 0.4
    f = (f + f[:, ::-1] + f[::-1] + f[::-1, ::-1]) / 4
    f = np.clip((f - 0.5) * 2.6 + 0.5, 0, 1)
    return opaque(color, f, 1.1)


def rock():
    n = 256
    f = noise(n, n, (6, 6), 41) * 0.4 + noise(n, n, (17, 17), 42) * 0.3 + noise(n, n, (60, 60), 43) * 0.3
    f = (f + f[:, ::-1]) / 2
    c = opaque((0.42, 0.405, 0.38), np.clip((f - 0.5) * 2.2 + 0.5, 0, 1), 0.75)
    lichen = smooth(0.60, 0.68, noise(n, n, (15, 15), 45) * 0.7 + noise(n, n, (50, 50), 46) * 0.3)
    return c * (1 - 0.5 * lichen[..., None]) + np.array((0.50, 0.50, 0.42)) * 0.5 * lichen[..., None]


def dense():
    s = Sheet(seed=11, ground=(0.055, 0.08, 0.03))
    for k in range(2600):
        lift = 0.45 + 0.6 * k / 2600
        s.leaf(s.rng.random(), s.rng.random(), s.rng.uniform(0, 2 * np.pi), 0.06, 0.02, shaded(s.rng, np.array((0.18, 0.245, 0.09)) * lift, 0.4))
    return s.color


def paint():
    """(H, W, 4) in 0..1, sRGB."""
    out = np.ones((H, W, 4))
    cut = {"cedar": cedar(), "pine": pine(), "leaves": leaves(), "reeds": reeds(), "blossom": blossom(), "bamboo": bamboo(), "stars": mark("stars"), "coins": mark("coins")}
    solid = {"bark": bark((0.30, 0.205, 0.14), 22, 21), "pine_bark": bark((0.36, 0.25, 0.18), 16, 31, True), "rock": rock(), "dense": dense()}
    solid |= {"thatch": thatch(), "planks": planks(), "tiles": tiles(), "plaster": plaster(), "cloth": cloth(), "culm": culm(), "shoji": shoji()}
    solid |= {"beam": planks(128, 3, (0.20, 0.145, 0.10), 73), "vermilion": flat((0.52, 0.115, 0.065), 75, 0.35), "stone": flat((0.40, 0.395, 0.375), 77, 0.7), "dark": flat((0.045, 0.038, 0.032), 79)}
    for name, (x, y, w, h) in REGIONS.items():
        box = np.s_[y : y + h, x : x + w]
        if name in cut:
            s = cut[name]
            a = s.alpha[..., None]
            # Transparent texels take the average colour, or edges get a halo.
            mean = (s.color * a).sum((0, 1)) / a.sum()
            edge = s.alpha.copy()
            edge[:3], edge[-3:], edge[:, :3], edge[:, -3:] = 0, 0, 0, 0
            if name in ("cedar", "reeds"):
                edge[-3:] = s.alpha[-3:]
            out[box] = np.dstack([s.color * a + mean * (1 - a), edge])
        else:
            out[box][..., :3] = solid[name]
    return np.clip(out, 0, 1)


def mips(linear, count):
    """Halves the image `count - 1` times. Cut-outs keep the share of texels
    that pass the shader's test, or trees would go bald in the distance."""
    levels = [linear]
    share = {}
    for name in CUT:
        x, y, w, h = REGIONS[name]
        share[name] = (linear[y : y + h, x : x + w, 3] > 0.5).mean()
    img = linear.copy()
    for k in range(1, count):
        a = img[..., 3:]
        weight = a + 0.02
        quad = lambda v: v[::2, ::2] + v[1::2, ::2] + v[::2, 1::2] + v[1::2, 1::2]
        img = np.dstack([quad(img[..., :3] * weight) / quad(weight), quad(a) / 4])
        level = img.copy()
        for name, want in share.items():
            x, y, w, h = (v >> k for v in REGIONS[name])
            part = level[y : y + h, x : x + w, 3]
            cut = np.quantile(part, 1 - want)
            part *= 0.5 / max(cut, 1e-3)
        levels.append(np.clip(level, 0, 1))
    return levels


if __name__ == "__main__":
    import sys

    from PIL import Image

    img = paint()
    seen = img[..., :3] * img[..., 3:] + np.array((0.6, 0.65, 0.75)) * (1 - img[..., 3:])
    Image.fromarray((seen * 255).astype("uint8")).save(sys.argv[1])
