"""Makes the atlas of leaves, bark and stone, and of what houses are made of.

The trees' bark, twigs and leaves are scans; the rest is painted.

foliage.ktx2: RGB = colour, A = where there is leaf. Leaves have a middling
green; the game tints each plant.
foliage_normal.ktx2: RG = normal, x to the right and y up in the region. Flat
where the atlas is painted, apart from leaves.
"""
import sys
from functools import cache
from pathlib import Path

import numpy as np

sys.path.append(str(Path(__file__).resolve().parents[1] / "textures"))

from atlas import noise, smooth  # noqa: E402
from scans import scan  # noqa: E402

W, H = 1024, 3072
# Left, top, width, height in texels.
REGIONS = {
    "fern": (0, 0, 256, 256),
    "grass": (256, 0, 256, 256),
    "flowers": (512, 0, 256, 256),
    "reeds": (768, 0, 256, 256),
    # Sawn wood, and the bark of broad-leaved trees.
    "rings": (0, 256, 256, 256),
    "grey_bark": (256, 256, 256, 256),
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
    # What the camera sees most of in a forest, twice as fine.
    "cedar": (0, 1024, 512, 512),
    "pine": (512, 1024, 512, 512),
    "leaves": (0, 1536, 512, 512),
    "bark": (512, 1536, 256, 512),
    "pine_bark": (768, 1536, 256, 512),
    # What the seasons bring. Maple leaves are grey: the game dyes them.
    "maple": (0, 2048, 512, 512),
    "twigs": (512, 2048, 512, 512),
    # Villages, camps and what stands in the distance.
    "castle": (0, 2560, 512, 256),
    "ishigaki": (512, 2560, 512, 256),
    "mud_wall": (0, 2816, 256, 128),
    "straw_rope": (0, 2944, 128, 128),
    "soil": (128, 2944, 128, 128),
    "greens": (256, 2816, 256, 256),
    "white": (512, 2816, 128, 128),
    "gilt": (640, 2816, 128, 128),
    "hide": (512, 2944, 128, 128),
    # Whole trees, for the hills around. FAR_TREES in nature.rs knows where.
    "far_cedar": (768, 2816, 128, 256),
    "far_pine": (896, 2816, 128, 128),
    "far_leaves": (896, 2944, 128, 128),
}
# Regions with holes; the others are solid.
CUT = ("cedar", "pine", "leaves", "maple", "twigs", "fern", "grass", "flowers", "reeds", "blossom", "bamboo", "stars", "coins", "greens", "far_cedar", "far_pine", "far_leaves")


# Cut-outs from the scans: left, top, right and bottom, then where the stem is
# cut, all in 512ths of the picture, and the angle at which it grows.
UP = np.pi / 2
FIR = ("fir_tree_01", "twig", [(98, 22, 222, 160, 157, 159, UP), (333, 18, 484, 190, 415, 188, UP), (155, 205, 330, 398, 247, 396, UP), (325, 230, 494, 426, 404, 424, UP), (253, 132, 324, 206, 277, 204, UP), (274, 50, 303, 118, 287, 117, UP)])
PINE = ("pine_tree_01", "twig", [(14, 20, 114, 212, 70, 210, UP), (336, 172, 482, 264, 344, 238, 0.32)])
LEAF = ("island_tree_01", "leaves", [(6, 8, 78, 206, 46, 204, UP), (83, 8, 176, 202, 139, 200, UP), (184, 14, 250, 188, 211, 186, UP), (262, 22, 335, 188, 305, 186, UP), (353, 8, 422, 212, 387, 210, UP), (108, 294, 186, 500, 161, 498, UP), (216, 306, 292, 500, 252, 498, UP)])
FROND = ("fern_02", None, [(277, 10, 338, 239, 310, 236, UP), (262, 260, 323, 488, 294, 484, UP)])


def attached(mask, x, y):
    """The part of a mask that hangs together with what is nearest to a point:
    scraps of other cut-outs lie between them."""
    ys, xs = np.nonzero(mask)
    k = np.argmin((xs - x) ** 2 + (ys - y) ** 2)
    got = np.zeros_like(mask)
    got[ys[k], xs[k]] = True
    while True:
        grown = got.copy()
        for axis in (0, 1):
            for step in (1, -1):
                grown |= np.roll(grown, step, axis)
        grown &= mask
        if (grown == got).all():
            return got
        got = grown


class Cutout:
    """A twig or leaf from a scan. Its colour is relative to its mean."""

    def __init__(self, color, alpha, normal, box):
        k = color.shape[0] / 512
        x0, y0, x1, y1, bx, by = (int(v * k) for v in box[:6])
        cut = np.s_[y0:y1, x0:x1]
        a = smooth(0.35, 0.75, alpha[cut][..., :1])
        a = a * attached(a[..., 0] > 0.3, bx - x0, by - y0)[..., None]
        rel = color[cut] / ((color[cut] * a).sum((0, 1)) / a.sum())
        n = normal[cut][..., :2] * 2 - 1
        n = n - (n * a).sum((0, 1)) / a.sum()
        self.root, self.angle = np.array((bx - x0, by - y0), float), box[6]
        self.length = max(x1 - x0, y1 - y0)
        # Halved again and again, to be drawn small.
        self.levels = [np.dstack([rel * a, a, n * a])]
        while min(self.levels[-1].shape[:2]) > 8:
            v = self.levels[-1]
            v = v[: v.shape[0] // 2 * 2, : v.shape[1] // 2 * 2]
            self.levels.append((v[::2, ::2] + v[1::2, ::2] + v[::2, 1::2] + v[1::2, 1::2]) / 4)


@cache
def cutouts(name, part, boxes):
    maps = [f"{part}_diff", f"{part}_alpha", f"{part}_nor_gl"] if part else ["Diffuse", "Alpha", "nor_gl"]
    color, alpha, normal = scan(name, maps, "2k")
    return [Cutout(color, alpha, normal, b) for b in boxes]


def pieces(source):
    name, part, boxes = source
    return cutouts(name, part, tuple(boxes))


class Sheet:
    """Leaves painted one over the other. x runs right and y up, both 0..1."""

    def __init__(self, n=256, seed=1, ground=(0.10, 0.15, 0.05)):
        self.n, self.rng = n, np.random.default_rng(seed)
        self.color, self.alpha = np.ones((n, n, 3)) * ground, np.zeros((n, n))
        self.normal = np.zeros((n, n, 2))

    def stamp(self, piece, x, y, angle, length, color, wide=1.0, flip=False, grey=False):
        """Lays a cut-out with its stem at (x, y), growing along `angle`."""
        n = self.n
        x0, x1 = int(max((x - length * 1.1) * n, 0)), int(min((x + length * 1.1) * n + 2, n))
        y0, y1 = int(max((1 - y - length * 1.1) * n, 0)), int(min((1 - y + length * 1.1) * n + 2, n))
        if x0 >= x1 or y0 >= y1:
            return
        scale = piece.length / (length * n)
        level = min(max(int(round(np.log2(max(scale, 1)))), 0), len(piece.levels) - 1)
        src, shrink = piece.levels[level], scale / 2**level
        py, px = np.mgrid[y0:y1, x0:x1]
        dx, dy = px + 0.5 - x * n, (1 - y) * n - (py + 0.5)
        # Along the twig and across it, then to where that is in the scan.
        c, s = np.cos(angle), np.sin(angle)
        u, v = dx * c + dy * s, (-dx * s + dy * c) / wide * (-1 if flip else 1)
        ca, sa = np.cos(piece.angle), np.sin(piece.angle)
        sx = piece.root[0] / 2**level + (u * ca - v * sa) * shrink - 0.5
        sy = piece.root[1] / 2**level - (u * sa + v * ca) * shrink - 0.5
        h, w = src.shape[:2]
        inside = (sx > 0) & (sy > 0) & (sx < w - 1.01) & (sy < h - 1.01)
        ix, iy = np.clip(sx, 0, w - 2).astype(int), np.clip(sy, 0, h - 2).astype(int)
        fx, fy = np.clip(sx - ix, 0, 1)[..., None], np.clip(sy - iy, 0, 1)[..., None]
        got = (src[iy, ix] * (1 - fx) + src[iy, ix + 1] * fx) * (1 - fy) + (src[iy + 1, ix] * (1 - fx) + src[iy + 1, ix + 1] * fx) * fy
        got = got * inside[..., None]
        a = got[..., 3:4]
        rel = got[..., :3].mean(axis=2, keepdims=True) if grey else got[..., :3]
        # The scan's normal turns with the twig.
        turn = angle - piece.angle
        nx, ny = got[..., 4], got[..., 5]
        if flip:
            # Mirrored across the way it grows.
            along, across = nx * ca + ny * sa, -(-nx * sa + ny * ca)
            nx, ny = along * ca - across * sa, along * sa + across * ca
        slope = np.dstack([nx * np.cos(turn) - ny * np.sin(turn), nx * np.sin(turn) + ny * np.cos(turn)])
        box = np.s_[y0:y1, x0:x1]
        self.color[box] = self.color[box] * (1 - a) + np.asarray(color) * rel
        self.normal[box] = self.normal[box] * (1 - a) + slope
        self.alpha[box] = np.maximum(self.alpha[box], a[..., 0])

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
        # Rounded across, like a gutter upside down.
        across = np.clip(v * 2, -1, 1) * 0.45
        self.normal[box] = self.normal[box] * (1 - a[..., None]) + np.dstack([-s * across, c * across]) * a[..., None]
        self.alpha[box] = np.maximum(self.alpha[box], a)


def shaded(rng, color, spread):
    return np.asarray(color) * (1 + spread * (rng.random() - 0.5)) * (1 + 0.12 * (rng.random(3) - 0.5))


WOOD = (0.20, 0.13, 0.08)


def cedar():
    """A bough of sugi: sprays in tufts along a few twigs that hang from one
    stem, with light between them. The sprays are of fir, whose needles are as
    short."""
    s, sprays = Sheet(512, seed=3), []
    s.leaf(0.5, 0.0, UP, 0.84, 0.012, WOOD)
    for k in range(9):
        t = k / 8
        for side in (1, -1):
            a = UP - side * (1.05 - 0.55 * t) * s.rng.uniform(0.85, 1.12)
            length = 0.42 * (1 - 0.55 * t) * s.rng.uniform(0.75, 1.12)
            y = 0.05 + 0.72 * t + s.rng.uniform(-0.03, 0.03)
            s.leaf(0.5, y, a, length * 0.9, 0.007, WOOD)
            for f in np.arange(0.12, 1.0, 0.052 / length):
                b = a + s.rng.choice((1, -1)) * s.rng.uniform(0.15, 0.75) * (1.1 - f)
                sprays.append((0.5 + np.cos(a) * length * f, y + np.sin(a) * length * f, b, s.rng.uniform(0.13, 0.19) * (1.1 - 0.3 * f)))
    for k in range(5):
        sprays.append((0.5, 0.70 + 0.04 * k, UP + s.rng.normal(0, 0.35), 0.17))
    s.rng.shuffle(sprays)
    for k, (x, y, a, length) in enumerate(sprays):
        lift = (0.62 + 0.50 * k / len(sprays)) * s.rng.uniform(0.88, 1.12)
        piece = pieces(FIR)[s.rng.integers(6)]
        # Narrower than fir: sugi's shoots are ropes, not combs.
        s.stamp(piece, x, y, a, length, shaded(s.rng, np.array((0.168, 0.214, 0.106)) * lift, 0.22), wide=0.72, flip=s.rng.random() < 0.5)
    return s


def pine():
    """Tufts of needles at the ends of forked twigs, with gaps between them."""
    s, tufts = Sheet(512, seed=5), []
    for k in range(8):
        a, length = k / 8 * 2 * np.pi + s.rng.normal(0, 0.12), s.rng.uniform(0.25, 0.31)
        s.leaf(0.5, 0.5, a, length, 0.011, (0.24, 0.15, 0.10))
        for i in range(6):
            f, b = 0.25 + 0.75 * (i + s.rng.random()) / 6, a + (1 if i % 2 else -1) * s.rng.uniform(0.2, 0.7)
            tufts.append((0.5 + np.cos(a) * length * f, 0.5 + np.sin(a) * length * f, b))
    s.rng.shuffle(tufts)
    for k, (x, y, a) in enumerate(tufts):
        lift = (0.62 + 0.50 * k / len(tufts)) * s.rng.uniform(0.88, 1.12)
        s.stamp(pieces(PINE)[k % 2], x, y, a, s.rng.uniform(0.17, 0.23), shaded(s.rng, np.array((0.205, 0.232, 0.118)) * lift, 0.25), wide=1.15, flip=s.rng.random() < 0.5)
    return s


def forked(s, stems, reach, color):
    """Twigs from the middle outwards with a fork on each side, as (x, y, angle, length)."""
    out = []
    for k in range(stems):
        a, length = k / stems * 2 * np.pi + s.rng.normal(0, 0.15), s.rng.uniform(*reach)
        s.leaf(0.5, 0.5, a, length, 0.008, color)
        out.append((0.5, 0.5, a, length))
        for turn in (1, -1):
            f, b = s.rng.uniform(0.35, 0.65), a + turn * s.rng.uniform(0.45, 0.75)
            x, y = 0.5 + np.cos(a) * length * f, 0.5 + np.sin(a) * length * f
            s.leaf(x, y, b, length * 0.45, 0.005, color)
            out.append((x, y, b, length * 0.45))
    return out


def leaves():
    """Twigs of small broad leaves, with gaps between them."""
    s, spots = Sheet(512, seed=7), []
    for x, y, a, length in forked(s, 9, (0.31, 0.40), WOOD):
        for i in range(int(length * 84)):
            f = 0.12 + 0.88 * s.rng.random()
            spots.append((x + np.cos(a) * length * f, y + np.sin(a) * length * f, a + s.rng.choice((1, -1)) * s.rng.uniform(0.25, 1.15)))
    s.rng.shuffle(spots)
    for k, (x, y, a) in enumerate(spots):
        lift = 0.62 + 0.52 * k / len(spots)
        s.stamp(pieces(LEAF)[k % 7], x, y, a, s.rng.uniform(0.058, 0.084), shaded(s.rng, np.array((0.225, 0.272, 0.110)) * lift, 0.34), wide=s.rng.uniform(0.8, 1.25), flip=k % 2 == 0)
    return s


def maple():
    """Momiji: small leaves like open hands, lying in flat sprays. Grey: the
    game dyes them."""
    s, spots = Sheet(512, seed=17, ground=(0.30, 0.30, 0.30)), []
    for x, y, a, length in forked(s, 8, (0.31, 0.40), (0.30, 0.27, 0.26)):
        for i in range(int(length * 46)):
            f, off = 0.15 + 0.85 * s.rng.random(), s.rng.normal(0, 0.020, 2)
            spots.append((x + np.cos(a) * length * f + off[0], y + np.sin(a) * length * f + off[1], a + s.rng.normal(0, 0.8)))
    s.rng.shuffle(spots)
    for k, (x, y, a) in enumerate(spots):
        lift, size = 0.62 + 0.52 * k / len(spots), s.rng.uniform(0.040, 0.058)
        color = shaded(s.rng, np.array((0.56, 0.54, 0.52)) * lift, 0.34)
        for i, (lobe, long) in enumerate(((-2.1, 0.55), (-1.05, 0.86), (1.05, 0.86), (2.1, 0.55), (0, 1.0))):
            s.stamp(pieces(LEAF)[i], x, y, a + lobe, size * long, color, wide=0.85, grey=True)
    return s


def twigs():
    """Winter: what holds a crown up, forking ever finer."""
    s = Sheet(512, seed=19, ground=(0.27, 0.235, 0.21))

    def grow(x, y, a, length, width, depth):
        color = np.array((0.30, 0.255, 0.22)) * s.rng.uniform(0.8, 1.15)
        s.leaf(x, y, a, length, width, color, tip=0.35)
        if depth == 0:
            return
        for i in range(4 if depth > 1 else 3):
            f = 0.30 + 0.65 * (i + s.rng.random()) / 4
            turn = (1 if i % 2 else -1) * s.rng.uniform(0.35, 0.80)
            grow(x + np.cos(a) * length * f, y + np.sin(a) * length * f, a + turn, length * s.rng.uniform(0.42, 0.60), max(width * 0.62, 0.0052), depth - 1)

    for k in range(7):
        grow(0.5, 0.5, k / 7 * 2 * np.pi + s.rng.normal(0, 0.18), s.rng.uniform(0.30, 0.38), 0.013, 2)
    return s


def fern():
    """One frond, broad at its foot. It is made of whole fronds of a simpler
    fern, since those of the woods are divided twice."""
    s = Sheet(seed=17)
    s.leaf(0.5, 0.0, np.pi / 2, 0.95, 0.012, (0.20, 0.17, 0.08))
    for k in range(17):
        t = k / 16
        for side in (1, -1):
            a = UP - side * (1.25 - 0.55 * t) * s.rng.uniform(0.94, 1.06)
            long = 0.46 * (1 - t) ** 0.75 * min(1, 0.55 + 3 * t) + 0.03
            color = shaded(s.rng, np.array((0.150, 0.205, 0.078)) * (0.80 + 0.35 * t), 0.18)
            s.stamp(pieces(FROND)[k % 2], 0.5, 0.05 + 0.87 * t, a, long, color, wide=1.15, flip=side < 0)
    return s


def grass():
    """Long meadow grass going to seed."""
    s = Sheet(seed=19)
    for k in range(190):
        x = s.rng.uniform(0.05, 0.95)
        dry = s.rng.random() < 0.18
        color = (0.36, 0.335, 0.165) if dry else (0.215, 0.272, 0.098)
        s.leaf(x, -0.02, np.pi / 2 + s.rng.normal(0, 0.17), s.rng.uniform(0.28, 0.80) * (1 - 0.72 * abs(2 * x - 1) ** 2.5), 0.012, shaded(s.rng, np.array(color) * (0.75 + 0.3 * k / 190), 0.4), tip=0.45)
    for k in range(16):
        x, lean, length = s.rng.uniform(0.25, 0.75), np.pi / 2 + s.rng.normal(0, 0.13), s.rng.uniform(0.62, 0.84)
        s.leaf(x, 0, lean, length, 0.007, (0.40, 0.36, 0.20), tip=0.3)
        s.leaf(x + np.cos(lean) * length * 0.86, np.sin(lean) * length * 0.86, lean, 0.13, 0.020, shaded(s.rng, (0.50, 0.42, 0.26), 0.25))
    return s


def flowers():
    """Wild flowers among low grass: yellow, white and violet."""
    s = Sheet(seed=23)
    for k in range(130):
        x = s.rng.uniform(0.05, 0.95)
        s.leaf(x, -0.02, np.pi / 2 + s.rng.normal(0, 0.24), s.rng.uniform(0.22, 0.52) * (1 - 0.7 * abs(2 * x - 1) ** 2.5), 0.014, shaded(s.rng, (0.215, 0.285, 0.10), 0.45), tip=0.5)
    for k in range(34):
        x, lean, length = s.rng.uniform(0.10, 0.90), np.pi / 2 + s.rng.normal(0, 0.14), s.rng.uniform(0.40, 0.84)
        s.leaf(x, 0, lean, length, 0.008, (0.24, 0.29, 0.11), tip=0.3)
        px, py = x + np.cos(lean) * length * 0.95, np.sin(lean) * length * 0.95
        color, size = ((0.60, 0.48, 0.11), 0.034) if k % 3 else ((0.56, 0.55, 0.51), 0.036)
        if k % 5 == 0:
            color, size = (0.46, 0.36, 0.62), 0.036
        for petal in range(6):
            s.leaf(px, py, petal * 1.05 + k, size, size * 0.75, shaded(s.rng, color, 0.2), tip=1.4)
        s.leaf(px - 0.008, py, 0, 0.018, 0.018, (0.50, 0.36, 0.10))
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
        s.leaf(x + np.cos(lean) * length * 0.9, np.sin(lean) * length * 0.9, lean + 0.1, 0.17, 0.036, (0.50, 0.44, 0.33))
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


def greens():
    """A radish or cabbage from the side: broad leaves from one root."""
    s = Sheet(seed=37)
    for k in range(34):
        lean = (s.rng.random() - 0.5) * 2.5 * (1 - 0.4 * k / 34)
        length = s.rng.uniform(0.40, 0.86) * (1 - 0.18 * abs(lean))
        s.leaf(0.5 + 0.05 * lean, 0.0, np.pi / 2 - lean, length, 0.17 * length + 0.03, shaded(s.rng, np.array((0.225, 0.330, 0.115)) * (0.65 + 0.5 * k / 34), 0.35), vein=0.35, tip=1.5)
    return s


def crown(n, seed, tone, masses, trunk):
    """A whole tree from the side. `masses`: middles, radii and brightness of
    clumps of leaves, back to front."""
    s = Sheet(n, seed=seed)
    s.leaf(0.5, -0.02, np.pi / 2, trunk[0], trunk[1], (0.17, 0.12, 0.085), tip=0.25)
    for x, y, rx, ry, lift in masses:
        for _ in range(int(46 + 5200 * rx * ry)):
            a, r = s.rng.uniform(0, 2 * np.pi), np.sqrt(s.rng.random())
            dx, dy = np.cos(a) * r, np.sin(a) * r
            # Lit from above, dark underneath.
            light = lift * (0.80 + 0.38 * dy + 0.10 * dx)
            s.leaf(x + dx * rx, y + dy * ry, s.rng.uniform(0, 2 * np.pi), 0.030, 0.017, shaded(s.rng, np.array(tone) * light, 0.35))
    return s


def far_cedar():
    rng = np.random.default_rng(31)
    masses = []
    for k in range(34):
        f = k / 33
        reach = 0.215 * min(1, 0.55 + 1.5 * f) * (1 - f ** 1.8) ** 0.8 + 0.012
        masses.append((0.5 + rng.uniform(-1, 1) * reach * 0.75, 0.13 + 0.83 * f, reach * 0.55 + 0.012, 0.034, rng.uniform(0.60, 1.0) * (0.75 + 0.3 * f)))
    s = crown(256, 41, (0.182, 0.214, 0.098), masses, (0.5, 0.030))
    s.color, s.alpha, s.normal = s.color[:, 64:192], s.alpha[:, 64:192], s.normal[:, 64:192]
    return s


def far_pine():
    rng = np.random.default_rng(32)
    masses = [(0.5 + rng.uniform(-0.30, 0.30) * (1.25 - 0.6 * k / 11), 0.40 + 0.50 * k / 11, rng.uniform(0.11, 0.19), 0.050, rng.uniform(0.65, 1.0)) for k in range(12)]
    return crown(128, 42, (0.200, 0.232, 0.112), masses, (0.85, 0.045))


def far_leaves():
    rng = np.random.default_rng(33)
    masses = []
    for k in range(17):
        a, r = 2.4 * k, 0.29 * np.sqrt(k / 17)
        masses.append((0.5 + np.cos(a) * r * 1.12, 0.57 + np.sin(a) * r * 0.95, rng.uniform(0.10, 0.15), rng.uniform(0.09, 0.12), rng.uniform(0.62, 0.98)))
    return crown(128, 43, (0.225, 0.272, 0.110), sorted(masses, key=lambda m: -m[1]), (0.6, 0.050))


def castle():
    """A storey of a keep: white plaster with barred windows over black boards."""
    h, w = 256, 512
    y, x = np.mgrid[0:h, 0:w]
    u, v = (x + 0.5) / w, 1 - (y + 0.5) / h
    c = opaque((0.70, 0.69, 0.65), noise(h, w, (6, 12), 191) * 0.6 + noise(h, w, (30, 70), 192) * 0.4, 0.16)
    c = c * (0.80 + 0.20 * smooth(1.0, 0.75, v))[..., None]
    boards = smooth(0.40, 0.385, v)
    seams = smooth(0.42, 0.47, abs((u * 40) % 1 - 0.5)) + smooth(0.44, 0.48, abs((v * 10) % 1 - 0.5))
    c = c * (1 - boards[..., None]) + np.array((0.095, 0.085, 0.080)) * (1 - 0.5 * np.clip(seams, 0, 1))[..., None] * boards[..., None]
    f = (u * 6) % 1 - 0.5
    window = smooth(0.17, 0.155, abs(f)) * smooth(0.12, 0.105, abs(v - 0.62))
    bars = smooth(0.24, 0.30, abs((f * 17) % 1 - 0.5))
    c = c * (1 - window[..., None]) + (np.array((0.05, 0.045, 0.04)) * bars[..., None] + np.array((0.42, 0.41, 0.38)) * (1 - bars)[..., None]) * window[..., None]
    return c


def ishigaki():
    """Large stones fitted without mortar."""
    h, w = 256, 512
    seam = plates(w, h, 13, 7, 197)
    each = noise(h, w, (7, 13), 198)
    c = opaque((0.36, 0.35, 0.325), noise(h, w, (24, 48), 199) * 0.5 + noise(h, w, (70, 140), 200) * 0.5, 0.45)
    return c * ((0.70 + 0.6 * each) * (1 - 0.72 * seam**1.6))[..., None]


def mud_wall():
    """Layers of rammed clay and straw, washed out below."""
    h, w = 128, 256
    y, x = np.mgrid[0:h, 0:w]
    v = 1 - (y + 0.5) / h
    c = opaque((0.56, 0.455, 0.315), noise(h, w, (7, 14), 201) * 0.5 + noise(h, w, (50, 90), 202) * 0.5, 0.5)
    layers = 0.88 + 0.12 * np.sin(v * 7 * 2 * np.pi)
    return c * (layers * (0.62 + 0.38 * smooth(0.0, 0.30, v)))[..., None]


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
    """Straw laid down the slope, v up the roof: ends of bundles in ragged
    courses, weathered grey and dark where rain runs."""
    n = 256
    v = 1 - (np.arange(n) + 0.5)[:, None] / n
    straw = noise(n, n, (7, 150), 61) * 0.55 + noise(n, n, (16, 250), 62) * 0.45
    ragged = 0.55 * noise(n, n, (2, 90), 63) + 0.45 * noise(n, n, (2, 17), 66)
    course = (v * 4 + 0.42 * ragged) % 1
    ends = smooth(0, 0.10, course) * (1 - 0.18 * course)
    c = opaque((0.335, 0.290, 0.215), np.clip((straw - 0.5) * 1.8 + 0.5, 0, 1), 0.75) * (0.66 + 0.40 * ends)[..., None]
    grey = noise(n, n, (3, 22), 67)[..., None]
    c = c * (1 - 0.35 * grey) + c.mean(axis=2, keepdims=True) * 0.35 * grey
    moss = smooth(0.58, 0.78, noise(n, n, (5, 7), 64) * 0.7 + noise(n, n, (40, 60), 65) * 0.3)
    return c * (1 - 0.38 * moss[..., None]) + np.array((0.17, 0.19, 0.09)) * 0.38 * moss[..., None]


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


def plates(w, h, across, along, seed):
    """How near a place is to the furrow between two plates of bark, 0 to 1:
    the difference of the distances to the two nearest of some points."""
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:h, 0:w]
    bend = (noise(h, w, (along * 2, across), seed + 5) - 0.5) * 1.1
    u, v = (x + 0.5) / w * across + bend, (y + 0.5) / h * along
    points = np.array([(i + rng.random(), j + rng.random()) for i in range(-1, across + 1) for j in range(-1, along + 1)])
    first, second = np.full((h, w), 9.0), np.full((h, w), 9.0)
    for px, py in points:
        d = np.hypot(u - px, v - py)
        second = np.where(d < first, first, np.minimum(second, d))
        first = np.minimum(first, d)
    return 1 - smooth(0.0, 0.42, second - first)


def scanned_bark(name, w, h, color, contrast=1.0, moss=0.0, seed=0):
    """Bark from a scan, balanced to a colour, and its normals. It repeats by
    mirroring, which the models do."""
    diffuse, normal = scan(name, ["Diffuse", "nor_gl"])
    # As much of the scan as keeps its proportions, averaged down.
    k = min(diffuse.shape[0] // h, diffuse.shape[1] // w)
    shrink = lambda v: v[: h * k, : w * k].reshape(h, k, w, k, 3).mean((1, 3))
    c, n = shrink(diffuse), shrink(normal)[..., :2] * 2 - 1
    c = np.asarray(color) * (c / c.mean((0, 1))) ** contrast
    if moss:
        m = moss * smooth(0.54, 0.70, noise(h, w, (7, 5), seed) * 0.6 + noise(h, w, (60, 40), seed + 1) * 0.4)
        c = c * (1 - m[..., None]) + np.array((0.225, 0.255, 0.125)) * (0.6 + 0.8 * c.mean(axis=2, keepdims=True)) * m[..., None]
    return c, n - n.mean((0, 1))


def rings():
    """The end of a log, middle in the middle."""
    n = 256
    y, x = np.mgrid[0:n, 0:n]
    r = np.hypot(x - n / 2, y - n / 2) / (n / 2)
    wobble = noise(n, n, (5, 5), 51) * 0.10
    ring = 0.5 + 0.5 * np.sin((r + wobble) * 62)
    c = opaque((0.50, 0.40, 0.27), ring * 0.6 + noise(n, n, (40, 40), 52) * 0.4, 0.42) * (1.02 - 0.28 * r)[..., None]
    return c * (1 - 0.6 * smooth(0.90, 0.95, r))[..., None]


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
    """The colours alone."""
    return paint_all()[0]


@cache
def paint_all():
    """Colours, (H, W, 4) in 0..1, sRGB, and normals, (H, W, 2) in -1..1."""
    # Where nothing is painted, nothing may shine through in the distance.
    out = np.ones((H, W, 4)) * (0.20, 0.24, 0.12, 0.0)
    slopes = np.zeros((H, W, 2))
    cut = {"cedar": cedar(), "pine": pine(), "leaves": leaves(), "maple": maple(), "twigs": twigs(), "fern": fern(), "grass": grass(), "flowers": flowers(), "reeds": reeds(), "blossom": blossom(), "bamboo": bamboo(), "stars": mark("stars"), "coins": mark("coins"), "greens": greens()}
    cut |= {"far_cedar": far_cedar(), "far_pine": far_pine(), "far_leaves": far_leaves()}
    barks = {
        "bark": scanned_bark("japanese_cedar_bark", 256, 512, (0.275, 0.228, 0.185), 1.7, 0.25, 21),
        "pine_bark": scanned_bark("pine_bark", 256, 512, (0.350, 0.272, 0.215), 1.1),
        "grey_bark": scanned_bark("jolcham_oak_bark_01", 256, 256, (0.325, 0.300, 0.260), 1.15),
    }
    solid = {name: color for name, (color, _) in barks.items()}
    solid |= {
        "rings": rings(),
        "rock": rock(), "dense": dense()}
    solid |= {"thatch": thatch(), "planks": planks(), "tiles": tiles(), "plaster": plaster(), "cloth": cloth(), "culm": culm(), "shoji": shoji()}
    solid |= {"beam": planks(128, 3, (0.20, 0.145, 0.10), 73), "vermilion": flat((0.52, 0.115, 0.065), 75, 0.35), "stone": flat((0.40, 0.395, 0.375), 77, 0.7), "dark": flat((0.045, 0.038, 0.032), 79)}
    solid |= {"castle": castle(), "ishigaki": ishigaki(), "mud_wall": mud_wall(), "straw_rope": flat((0.50, 0.41, 0.22), 203, 0.5, 14), "soil": flat((0.22, 0.155, 0.10), 205, 0.7, 12)}
    solid |= {"white": flat((0.68, 0.67, 0.63), 207, 0.18), "gilt": flat((0.72, 0.50, 0.14), 209, 0.3), "hide": flat((0.66, 0.56, 0.40), 211, 0.3)}
    for name, (x, y, w, h) in REGIONS.items():
        box = np.s_[y : y + h, x : x + w]
        if name in cut:
            s = cut[name]
            a = s.alpha[..., None]
            # Transparent texels take the average colour, or edges get a halo.
            mean = (s.color * a).sum((0, 1)) / a.sum()
            edge = s.alpha.copy()
            # What touches the edge of a region shows as a line in the distance.
            edge[:3], edge[-3:], edge[:, :3], edge[:, -3:] = 0, 0, 0, 0
            if name in ("cedar", "far_cedar", "far_pine", "far_leaves", "fern", "grass", "flowers", "reeds"):
                edge[-3:] = s.alpha[-3:]
            out[box] = np.dstack([s.color * a + mean * (1 - a), edge])
            slopes[box] = s.normal
        else:
            if name in barks:
                slopes[box] = barks[name][1]
            out[box][..., :3] = solid[name]
            out[box][..., 3] = 1
    return np.clip(out, 0, 1), slopes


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
    from PIL import Image

    img = paint()
    seen = img[..., :3] * img[..., 3:] + np.array((0.6, 0.65, 0.75)) * (1 - img[..., 3:])
    Image.fromarray((seen * 255).astype("uint8")).save(sys.argv[1])
