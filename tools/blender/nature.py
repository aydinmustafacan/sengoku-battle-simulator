"""Trees, undergrowth, reeds and rocks, at four levels of detail.

A plant is cards painted with leaves around a solid, darker core: the core
hides that there are few cards. Normals point away from the middle of the crown
rather than off each card, so a crown is lit as one body.

Every vertex says in its second UV which passes draw it and how far the wind
moves it, see PASSES. Shadows come from separate, simpler shapes: testing each
leaf's texture again in every shadow map would cost more than it shows.
"""
import math

import numpy as np

from foliage import H, REGIONS, W
from shapes import unit, vec

Z = vec(0, 0, 1)
# Both passes, only what the camera sees, only shadows, and a card of leaves,
# which only the camera sees and which fades when seen from its edge.
SEEN_AND_SHADOW, SEEN, SHADOW, CARD = 0, 1, 2, 3
LEVELS = 4


class Plant:
    def __init__(self, detail, seed):
        self.detail, self.rng = detail, np.random.default_rng(seed)
        self.points, self.normals, self.faces = [], [], []
        self.uvs, self.passes, self.colors = [], [], []

    def pick(self, *choices):
        return choices[min(self.detail, len(choices) - 1)]

    def vertex(self, p, n, uv, passes, sway, shade, leaf, moss=0):
        """`uv` in texels of the atlas from the top left; `leaf`: how much the
        plant's tint applies; `moss`: whether any can grow here."""
        self.points.append(tuple(p))
        self.normals.append(tuple(unit(n)))
        self.uvs.append((uv[0] / W, 1 - uv[1] / H))
        self.passes.append((passes, sway))
        self.colors.append((shade, leaf, moss, 1))
        return len(self.points) - 1

    def at(self, region, u, v, pad=2):
        x, y, w, h = REGIONS[region]
        return x + pad + u * (w - 2 * pad), y + pad + (1 - v) * (h - 2 * pad)

    def card(self, root, along, side, region, heart, sway, shade, droop=0.0, shadow=0.0):
        """A leaf card from `root` along `along`, `side` its half width. `heart`
        is the point the normals lead away from."""
        def corner(u, v):
            return root + along * v + side * (2 * u - 1) - Z * droop * v * v

        steps = (0, 0.5, 1) if droop and self.detail < 2 else (0, 1)
        rows = []
        for v in steps:
            row = []
            for u in (0, 1):
                p = corner(u, v)
                row.append(self.vertex(p, unit(p - heart) + Z * 0.35, self.at(region, u, v), CARD, sway * (0.4 + 0.6 * v), shade * (0.72 + 0.28 * v), 1))
            rows.append(row)
        for a, b in zip(rows, rows[1:]):
            self.faces.append((a[0], a[1], b[1], b[0]))
        if shadow:
            m = [corner(0.5 + (u - 0.5) * shadow, 0.5 + (v - 0.5) * shadow * 1.2) for u, v in ((0, 0), (1, 0), (1, 1), (0, 1))]
            self.faces.append(tuple(self.vertex(p, Z, (0, 0), SHADOW, sway, 1, 1) for p in m))

    def core(self, rings, region, n, passes, sway, shade, heart=None, rough=0.0, leaf=1):
        """A solid of horizontal rings (centre, radius x, radius y), closed at
        the ends if their radius is 0."""
        rows = []
        for k, (c, rx, ry) in enumerate(rings):
            row = []
            for i in range(n + 1):
                a = math.tau * (i % n) / n + 0.5 * k
                r = 1 + rough * math.sin(3 * a + 1.7 * k + self.rough_phase)
                d = vec(math.cos(a) * rx * r, math.sin(a) * ry * r, 0)
                p = c + d
                normal = p - heart if heart is not None else d + Z * 1e-3
                # Every face shows the whole region, mirrored from one to the
                # next: it can't repeat, since it has neighbours in the atlas.
                row.append(self.vertex(p, normal, self.at(region, i % 2, k % 2), passes, sway * k / (len(rings) - 1), shade, leaf))
            rows.append(row)
        for a, b in zip(rows, rows[1:]):
            for i in range(n):
                self.faces.append((a[i], a[i + 1], b[i + 1], b[i]))

    rough_phase = 0.4

    def limb(self, line, radii, region, n, passes, sway=(0.1, 0.3), shade=(0.8, 0.8), flare=0.0, rows=None):
        """A round branch, trunk or log along a row of points. The bark goes
        round in mirrored halves, and repeats every `rows` rings."""
        line = [np.asarray(p, float) for p in line]
        fold = lambda t: 1 - abs(t % 2 - 1)
        rings = []
        x = None
        for k, (p, r) in enumerate(zip(line, radii)):
            d = unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)])
            x = x if x is not None else vec(1, 0, 0) if abs(d[0]) < 0.8 else vec(0, 1, 0)
            x = unit(x - d * np.dot(x, d))
            y = np.cross(d, x)
            f = k / max(len(line) - 1, 1)
            ring = []
            for i in range(n + 1):
                a = math.tau * (i % n) / n
                out = x * math.cos(a) + y * math.sin(a)
                swell = 1 + (flare * (0.5 + 0.5 * math.sin(5 * a + self.rough_phase)) if k <= 1 else 0)
                v = fold(k / (rows or 1)) if rows or k else 0
                ring.append(self.vertex(p + out * r * swell, out, self.at(region, fold(2 * i / n), v), passes, sway[0] + (sway[1] - sway[0]) * f, shade[0] + (shade[1] - shade[0]) * f, 0))
            rings.append(ring)
        for a, b in zip(rings, rings[1:]):
            for i in range(n):
                self.faces.append((a[i], a[i + 1], b[i + 1], b[i]))

    def disc(self, c, x, y, region, n, shade=1.0):
        """A flat round end with the region's middle in its middle."""
        normal = np.cross(x, y)
        at = lambda a, r: self.at(region, 0.5 + 0.46 * r * math.cos(a), 0.5 + 0.46 * r * math.sin(a))
        self.faces.append(tuple(self.vertex(c + x * math.cos(a) + y * math.sin(a), normal, at(a, 1), SEEN_AND_SHADOW, 0, shade, 0) for a in (math.tau * i / n for i in range(n))))

    def trunk(self, line, radii, region):
        """A tree's stem, wider where its roots start."""
        n = self.pick(10, 7, 4, 3)
        keep = range(len(line)) if self.detail < 2 else (0, len(line) - 1)
        self.limb([line[k] for k in keep], [radii[k] for k in keep], region, n, SEEN_AND_SHADOW, (0.0, 0.25), (0.62, 0.85), flare=self.pick(0.45, 0.35, 0))

    def ball(self, c, r, squash, shade, shadow=1.12, up_only=False):
        """The dark inside of a clump of leaves, and the shadow it casts."""
        n, stacks = self.pick(8, 7, 6, 5), self.pick(5, 4, 3, 3)
        for grow, passes in ((1.0, SEEN), (shadow, SHADOW)):
            rings = []
            for k in range(stacks + 1):
                a = math.pi * k / stacks
                rings.append((c - Z * math.cos(a) * r * squash * grow, math.sin(a) * r * grow, math.sin(a) * r * grow))
            self.core(rings, "dense", n, passes, 0.3, shade, heart=c - Z * r * squash * 0.4, rough=0.12)

    def shade_ball(self, c, r, squash):
        """Only the shadow of a clump."""
        n = 6
        rings = [(c - Z * math.cos(math.pi * k / 3) * r * squash, math.sin(math.pi * k / 3) * r, math.sin(math.pi * k / 3) * r) for k in range(4)]
        self.core(rings, "dense", n, SHADOW, 0.3, 1)

    def panel(self, a, b, c, d, region, uv=(0, 0, 1, 1), leaf=0.0, sway=0.0, shade=(1.0, 1.0), passes=SEEN_AND_SHADOW, normal=None):
        """A flat piece with corners from the bottom left, seen from outside."""
        n = normal if normal is not None else unit(np.cross(b - a, d - a)) if np.linalg.norm(np.cross(b - a, d - a)) > 1e-9 else unit(np.cross(c - b, d - b))
        u0, v0, u1, v1 = uv
        corners = ((a, u0, v0, 0), (b, u1, v0, 0), (c, u1, v1, 1), (d, u0, v1, 1))
        self.faces.append(tuple(self.vertex(p, n, self.at(region, u, v), passes, sway * k, shade[k], leaf) for p, u, v, k in corners))

    def block(self, c, x, y, z, region, shade=(0.9, 1.0), leaf=0.0, bottom=False):
        """A box around c with half axes x, y, z."""
        p = lambda i, j, k: c + x * i + y * j + z * k
        self.panel(p(-1, -1, -1), p(1, -1, -1), p(1, -1, 1), p(-1, -1, 1), region, shade=shade, leaf=leaf)
        self.panel(p(1, 1, -1), p(-1, 1, -1), p(-1, 1, 1), p(1, 1, 1), region, shade=shade, leaf=leaf)
        self.panel(p(1, -1, -1), p(1, 1, -1), p(1, 1, 1), p(1, -1, 1), region, shade=shade, leaf=leaf)
        self.panel(p(-1, 1, -1), p(-1, -1, -1), p(-1, -1, 1), p(-1, 1, 1), region, shade=shade, leaf=leaf)
        self.panel(p(-1, -1, 1), p(1, -1, 1), p(1, 1, 1), p(-1, 1, 1), region, shade=(shade[1],) * 2, leaf=leaf)
        if bottom:
            self.panel(p(-1, 1, -1), p(1, 1, -1), p(1, -1, -1), p(-1, -1, -1), region, shade=(shade[0] * 0.7,) * 2, leaf=leaf)

    def clump(self, c, r, squash, cards, size, region, shade, heart, flat=0.0, sway=0.5):
        """Leaf cards over an ellipsoid. `flat`: how level they lie."""
        golden = math.pi * (3 - math.sqrt(5))
        for i in range(cards):
            z = 1 - 1.55 * (i + 0.5) / cards
            a = golden * i + self.rng.uniform(-0.3, 0.3)
            ring = math.sqrt(max(1 - z * z, 0))
            out = vec(math.cos(a) * ring, math.sin(a) * ring, z)
            p = c + out * vec(1, 1, squash) * r * self.rng.uniform(0.86, 1.04)
            facing = unit(unit(out * vec(1, 1, 1 / max(squash, 0.3))) * (1 - flat) + Z * flat + self.rng.normal(0, 0.28, 3))
            up = unit(np.cross(facing, unit(self.rng.normal(0, 1, 3))))
            side = np.cross(up, facing)
            s = size * self.rng.uniform(0.85, 1.2)
            lit = shade * (0.70 + 0.30 * (z + 1) / 2)
            self.card(p - up * s / 2, up * s, side * s / 2, region, heart, sway, lit, shadow=self.pick(0.62, 0.62, 0))


def turned(a, z=0.0):
    return vec(math.cos(a), math.sin(a), z)


def cedar(detail, seed):
    """Sugi: a tall crown with a rounded top, made of boughs whose foliage hangs
    in separate masses, open in places."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    # Slim, full, and one that lost its lower boughs in a dense wood.
    top, low, wide = [(9.6, 1.4, 1.50), (8.6, 0.9, 1.90), (10.0, 3.6, 1.55)][(seed - 1) % 3]
    lean = turned(seed * 2.0) * 0.16
    stem = lambda z: lean * math.sin(z / top * 2.4)
    m.trunk([stem(z) + Z * z for z in (-0.3, 0.3, 1.6, 3.2, 5.2, top - 0.8)], [0.32, 0.23, 0.185, 0.155, 0.10, 0.02], "bark")
    # Widest a third of the way up; a blunt top.
    reach = lambda f: wide * min(1.0, 0.66 + 1.15 * f) * max(1 - f ** 1.9, 0) ** 0.80 + 0.10
    n = m.pick(9, 7, 6, 5)
    steps = m.pick((0.05, 0.16, 0.28, 0.40, 0.52, 0.64, 0.76, 0.86), (0.05, 0.20, 0.36, 0.52, 0.68, 0.84), (0.03, 0.25, 0.50, 0.75, 0.93), (0.02, 0.35, 0.70, 0.96))
    for passes, grow in ((SEEN, m.pick(0.30, 0.36, 0.48, 0.56)), (SHADOW, 0.80)):
        rings = []
        for k, f in enumerate(steps):
            # The inside is as lumpy as the boughs around it.
            r = 0.02 if k in (0, len(steps) - 1) else reach(f) * grow * (1.12 if k % 2 else 0.84)
            rings.append((stem(low + (top - low) * f) + Z * (low + (top - low) * f), r, r))
        m.core(rings, "dense", n, passes, 0.5, m.pick(0.34, 0.40, 0.58, 0.74), heart=Z * (low + 1), rough=0.20)
    # Masses of foliage up the stem in a spiral; each is a few cards that hang
    # and cross, so that it has depth from every side.
    masses, cards, size = m.pick(84, 58, 34, 20), m.pick(5, 3, 2, 2), m.pick(1.10, 1.30, 1.62, 2.15)
    golden = math.pi * (3 - math.sqrt(5))
    for i in range(masses):
        f = ((i + 0.5) / masses) ** 1.12
        z, a = low + (top - low) * f * 0.97, golden * i + m.rng.uniform(-0.3, 0.3)
        out, r = turned(a), reach(f) * m.rng.uniform(0.70, 1.15)
        middle = stem(z) + Z * (z + 0.22 * r - 0.10) + out * r * 0.62
        heart = stem(z) + Z * (z - 0.9)
        big = size * (0.42 + 0.62 * r / wide) * m.rng.uniform(0.85, 1.15)
        if m.detail == 0 and f < 0.8:
            m.limb([stem(z) + Z * z, middle], [0.035, 0.012], "bark", 3, SEEN, (0.1, 0.5), (0.5, 0.6))
        for k in range(cards):
            turn = a + (k - (cards - 1) / 2) * m.pick(0.55, 0.75, 1.0) + m.rng.uniform(-0.25, 0.25)
            along = unit(turned(turn) + Z * (m.rng.uniform(-0.55, 0.30) + 0.75 * f * f)) * big * 1.12
            # Some lie level and more hang on edge: a crown is seen from the side.
            roll = m.rng.choice((1, -1)) * m.rng.uniform(0.35, 1.45)
            level = np.cross(unit(along), Z)
            side = (unit(level) * math.cos(roll) + np.cross(unit(along), unit(level)) * math.sin(roll)) * big * 0.52
            at = middle - along * 0.52 + m.rng.normal(0, 0.10, 3) * big
            lit = (0.62 + 0.38 * f) * (0.80 + 0.20 * min(r / reach(f), 1.1)) * m.rng.uniform(0.88, 1.08)
            m.card(at, along, side, "cedar", heart, 0.7, lit, droop=big * m.rng.uniform(0.20, 0.45), shadow=m.pick(0.55, 0.55, 0) if k < 2 else 0)
    if m.detail < 2:
        # Dead stubs under the crown.
        for i in range(m.pick(7, 3)):
            z, a = low * m.rng.uniform(0.55, 1.05) + 0.4, m.rng.uniform(0, math.tau)
            root = stem(z) + Z * z
            m.limb([root, root + turned(a, 0.12) * m.rng.uniform(0.35, 0.7)], [0.028, 0.008], "bark", 3, SEEN)
    # The leader, blunt with short shoots.
    for a in (0.3, 0.3 + math.pi / 2):
        m.card(stem(top) + Z * (top - 0.95), Z * 1.0, turned(a) * 0.38, "cedar", Z * 4, 1.0, 1.0)
    return m


def bough(m, root, end, r, region, bend=0.15):
    """A branch that carries a clump, sagging and then rising to it."""
    if m.detail > 1:
        return
    middle = (root + end) / 2 - Z * bend
    m.limb([root, middle, end] if m.detail == 0 else [root, end], [r, r * 0.75, r * 0.4] if m.detail == 0 else [r, r * 0.4], region, m.pick(6, 4), SEEN, (0.05, 0.4), (0.75, 0.55))


def pine(detail, seed):
    """Akamatsu: a bent red trunk that carries flat pads of needles."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    a0 = seed * 2.1
    tall, bent = [(1.0, 1.0), (1.18, 1.7), (0.84, 2.3)][(seed - 1) % 3]
    foot = [vec(0, 0, -0.3), vec(0, 0, 0.35)]
    line = foot + [turned(a0) * 0.32 * bent + Z * 1.5 * tall, turned(a0) * 0.36 * bent + Z * 2.4 * tall, turned(a0 + 0.8) * 0.12 * bent + Z * 3.6 * tall, turned(a0 + 2.5) * 0.32 * bent + Z * 5.0 * tall]
    m.trunk(line, [0.32, 0.23, 0.18, 0.155, 0.12, 0.05], "pine_bark")
    pads = [(line[5] + Z * 0.30, 1.10), (line[5] + turned(a0 + 3.3) * 0.95 - Z * 0.25, 0.85)]
    for i in range(8):
        a, z = a0 + 2.4 * i + m.rng.uniform(-0.3, 0.3), (2.70 + 0.28 * i) * tall
        pads.append((turned(a) * (1.66 - 0.12 * i) * m.rng.uniform(0.85, 1.15) + Z * z, m.rng.uniform(0.62, 0.98)))
    # Far off, neighbouring pads are one.
    pads = pads if m.detail < 2 else [(c, r * 1.22) for c, r in pads[:1] + pads[2::2] + pads[3:4]]
    for c, r in pads:
        stem = line[3] + (line[4] - line[3]) * min(max((c[2] - line[3][2]) / (line[4][2] - line[3][2]) - 0.25, 0), 1)
        bough(m, stem, c - Z * 0.18, 0.055, "pine_bark")
        m.ball(c, r * m.pick(0.52, 0.60, 0.80, 0.98), 0.26, m.pick(0.38, 0.45, 0.66, 0.85))
        m.clump(c, r * 0.94, 0.32, m.pick(20, 11, 5, 4), r * m.pick(0.86, 1.10, 1.6, 1.9), "pine", 1.0, c - Z * r * 0.6, flat=0.42)
    return m


def broadleaf(detail, seed):
    """Oak and the like: boughs that fork into many masses of leaves."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    a0 = seed * 1.7
    # Round, tall, and wide with a gap.
    tall, wide, count = [(1.0, 1.0, 9), (1.25, 0.82, 10), (0.88, 1.28, 9)][(seed - 1) % 3]
    fork = turned(a0) * 0.18 + Z * 1.75 * tall
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.35), turned(a0) * 0.12 + Z * 1.0 * tall, fork, turned(a0 + 2) * 0.15 + Z * 3.4 * tall], [0.42, 0.29, 0.235, 0.20, 0.07], "grey_bark")
    heart = Z * 2.7 * tall
    golden = math.pi * (3 - math.sqrt(5))
    count, swell = (count, 1.0) if m.detail < 2 else (5, 1.28)
    for i in range(count):
        h = (i + 0.5) / count
        ring = math.sqrt(max(1 - (h * 1.35 - 0.35) ** 2, 0)) * 1.42 * wide
        c = turned(a0 + golden * i) * ring * m.rng.uniform(0.80, 1.18) + Z * (2.35 + 2.35 * h + m.rng.uniform(-0.2, 0.2)) * tall
        r = m.rng.uniform(0.72, 1.12) * (1.05 - 0.2 * h) * swell
        bough(m, fork + Z * 0.7 * h * tall, c - Z * r * 0.3, 0.075, "grey_bark", bend=0.05)
        m.ball(c, r * m.pick(0.62, 0.70, 0.86, 1.0), 0.80, m.pick(0.36, 0.42, 0.60, 0.78))
        m.clump(c, r * 0.98, 0.84, m.pick(17, 10, 7, 5), r * m.pick(0.86, 1.10, 1.3, 1.6), "leaves", 1.0, heart * 0.5 + c * 0.5 - Z * 0.3)
    return m


def bush(detail, seed):
    m = Plant(detail, seed)
    m.rough_phase = seed
    for c, r in ((vec(0.15, 0, 0.32), 0.60), (vec(-0.42, 0.25, 0.22), 0.45), (vec(0.05, -0.45, 0.20), 0.38))[: m.pick(3, 3, 2, 2)]:
        m.ball(c, r * m.pick(0.60, 0.68, 0.88, 1.05), 0.80, m.pick(0.36, 0.42, 0.6, 0.8))
        m.clump(c, r * 0.95, 0.85, m.pick(15, 9, 4, 2), r * m.pick(1.0, 1.2, 1.5, 1.5), "leaves", 0.95, c - Z * 0.4, sway=0.3)
    return m


def fern(detail, seed):
    """A few ferns close together; each a ring of arching fronds."""
    m = Plant(detail, seed)
    plants = [(vec(0, 0, 0), 1.0), (vec(0.95, 0.35, 0), 0.75), (vec(-0.6, 0.85, 0), 0.85), (vec(-0.35, -0.9, 0), 0.65)]
    for at, size in plants[: m.pick(4, 4, 3, 2)]:
        per = m.pick(9, 7, 4, 3)
        for i in range(per):
            a = math.tau * i / per + m.rng.uniform(-0.25, 0.25)
            length = size * m.rng.uniform(0.62, 0.88)
            out = turned(a)
            half = np.cross(Z, out) * length * m.pick(0.34, 0.38, 0.55, 0.8)
            m.card(at + out * 0.04, out * length + Z * length * 0.95, half, "fern", at - Z * 0.5, 0.5, 1.0, droop=length * 0.62)
    return m


def sapling(detail, seed):
    """A young broad-leaved tree or cedar, about as tall as a man."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    if seed == 1:
        m.limb([vec(0, 0, -0.1), vec(0.04, 0, 0.9), vec(0.02, 0.05, 1.9)], [0.035, 0.026, 0.008], "grey_bark", m.pick(5, 4, 3, 3), SEEN_AND_SHADOW)
        for c, r in ((vec(0.05, 0.05, 1.75), 0.42), (vec(-0.15, 0.10, 1.20), 0.46), (vec(0.22, -0.12, 0.95), 0.36)):
            m.clump(c, r, 1.15, m.pick(8, 6, 3, 2), r * m.pick(1.3, 1.45, 2.0, 2.4), "leaves", 0.95, c - Z * 0.5, sway=0.7)
            m.shade_ball(c, r * 0.8, 1.0)
        return m
    m.limb([vec(0, 0, -0.1), vec(0, 0, 1.9)], [0.04, 0.01], "bark", m.pick(5, 4, 3, 3), SEEN_AND_SHADOW)
    rows, per = m.pick(8, 6, 4, 2), m.pick(6, 5, 4, 3)
    for k in range(rows):
        f = (k + 0.5) / rows
        for i in range(per):
            out, length = turned(math.tau * (i + 0.5 * (k % 2)) / per), 0.78 * (1 - f) + 0.18
            m.card(Z * (0.2 + 1.75 * f), out * length + Z * length * 0.25, np.cross(Z, out) * length * m.pick(0.42, 0.5, 0.7, 0.9), "cedar", Z * (1.75 * f - 0.8), 0.6, 0.7 + 0.3 * f, droop=length * 0.4, shadow=m.pick(0.6, 0.6, 0))
    m.card(Z * 1.5, Z * 0.75, vec(0.18, 0, 0), "cedar", Z * 0.5, 1.0, 1.0)
    return m


def log(detail, seed):
    """A fallen trunk with stubs of branches."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    n = m.pick(10, 7, 5, 4)
    line = [vec(-2.1, 0.05, 0.13), vec(-1.0, -0.04, 0.17), vec(0.3, 0.03, 0.16), vec(1.4, 0, 0.12), vec(2.3, 0.10, 0.08)]
    radii = [0.26, 0.24, 0.215, 0.19, 0.16]
    keep = range(5) if detail < 2 else (0, 4)
    m.limb([line[k] for k in keep], [radii[k] for k in keep], "bark", n, SEEN_AND_SHADOW, (0, 0), (0.85, 0.85))
    m.disc(line[0], vec(0, -0.26, 0), vec(0, 0, 0.26), "rings", n)
    m.disc(line[4], vec(0, 0.16, 0), vec(0, 0, 0.16), "rings", n, 0.8)
    if detail < 2:
        for x, a in ((-0.6, 0.9), (0.6, 2.4), (1.2, 1.3)):
            m.limb([vec(x, 0, 0.16), vec(x + 0.18, math.cos(a) * 0.55, 0.16 + math.sin(a) * 0.55)], [0.05, 0.025], "bark", 4, SEEN_AND_SHADOW, (0, 0), (0.8, 0.9))
    return m


def stump(detail, seed):
    """Where a cedar was felled."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    n = m.pick(11, 8, 5, 4)
    m.limb([vec(0, 0, -0.15), vec(0, 0, 0.12), vec(0, 0, 0.42)], [0.44, 0.33, 0.27], "bark", n, SEEN_AND_SHADOW, (0, 0), (0.65, 0.95), flare=m.pick(0.35, 0.3, 0), rows=5)
    m.disc(vec(0, 0, 0.42), vec(0.27, 0, 0), vec(0, 0.27, 0), "rings", n)
    return m


def tuft(m, region, tall, wide, n):
    """Cards of upright stems that cross each other at all angles."""
    for i in range(n):
        a = math.pi * i / n + m.rng.uniform(-0.25, 0.25)
        # Dense and tall in the middle, thinning out to single low blades, so
        # that a stand has no edge.
        far = m.rng.random() ** 0.75 * 1.45
        at = turned(m.rng.uniform(0, math.tau)) * far * wide * vec(1.25, 0.80, 0)
        lean = turned(m.rng.uniform(0, math.tau)) * tall * 0.16
        high = tall * (1.12 - 0.50 * far) * m.rng.uniform(0.75, 1.20)
        m.card(at - Z * 0.06, Z * high + lean, turned(a) * wide * m.rng.uniform(0.20, 0.34) * (1.15 - 0.35 * far), region, vec(0, 0, -3), 1.0, 1.0 - 0.10 * far)


def grass(detail, seed):
    """A stand of knee-high meadow grass, about four metres across."""
    m = Plant(detail, seed)
    tuft(m, "grass", 0.85, 1.6, m.pick(34, 20, 10, 5))
    return m


def flowers(detail, seed):
    """Wild flowers in a meadow."""
    m = Plant(detail, seed)
    tuft(m, "flowers", 0.50, 1.6, m.pick(28, 17, 8, 4))
    return m


def reeds(detail, seed):
    """Susuki grass and reeds at the water's edge."""
    m = Plant(detail, seed)
    for i in range(m.pick(5, 4, 3, 2)):
        a = math.pi * i / m.pick(5, 4, 3, 2) + m.rng.uniform(-0.2, 0.2)
        side = vec(math.cos(a), math.sin(a), 0) * 0.75
        at = np.cross(Z, unit(side)) * m.rng.uniform(-0.25, 0.25)
        m.card(at - Z * 0.05, Z * 1.45 + at * 0.4, side, "reeds", vec(0, 0, -1.5), 1.0, 1.0)
    return m


def cherry(detail, seed):
    """Sakura in bloom: a forked trunk under wide, low clouds of blossom."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    turn = lambda a: vec(math.cos(a), math.sin(a), 0)
    a0 = seed * 2.3
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.4), turn(a0) * 0.12 + Z * 1.4, turn(a0) * 0.2 + Z * 2.9], [0.38, 0.26, 0.21, 0.09], "bark")
    heart = Z * 2.4
    for c, r in [(turn(a0) * 0.3 + Z * 3.75, 1.30), (turn(a0 + 0.6) * 1.55 + Z * 3.05, 1.25), (turn(a0 + 2.7) * 1.60 + Z * 3.20, 1.20), (turn(a0 + 4.6) * 1.50 + Z * 2.90, 1.25)]:
        # What shows between the flowers is their own shadow, not green.
        m.clump(c, r * 0.62, 0.62, m.pick(12, 8, 4, 2), r * m.pick(1.0, 1.15, 1.5, 1.9), "blossom", 0.72, heart)
        m.clump(c, r, 0.62, m.pick(34, 20, 9, 5), r * m.pick(0.72, 0.92, 1.35, 1.9), "blossom", 1.0, heart)
        m.shade_ball(c, r, 0.62)
    return m


def maple(detail, seed):
    """Momiji: a low, forked tree whose leaves lie in broad, level sprays."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    a0 = seed * 1.9
    tall = (1.0, 1.22)[(seed - 1) % 2]
    fork = turned(a0) * 0.16 + Z * 1.15 * tall
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.3), turned(a0) * 0.08 + Z * 0.7 * tall, fork, turned(a0 + 1.5) * 0.3 + Z * 3.2 * tall], [0.32, 0.21, 0.165, 0.14, 0.04], "grey_bark")
    heart = Z * 2.1 * tall
    count = 9 if m.detail < 2 else 5
    for i in range(count):
        h = (i + 0.5) / count
        c = turned(a0 + 2.4 * i) * (1.75 * math.sqrt(max(1 - h * h, 0)) + 0.1) * m.rng.uniform(0.85, 1.1) + Z * (1.85 + 2.3 * h) * tall
        r = m.rng.uniform(0.85, 1.15) * (1.1 - 0.25 * h) * (1 if m.detail < 2 else 1.3)
        bough(m, fork + Z * 0.6 * h * tall, c - Z * 0.12, 0.055, "grey_bark", bend=-0.1)
        # Light comes through: only a thin dark heart, in the leaves' own colour.
        m.clump(c, r * 0.55, 0.40, m.pick(5, 3, 2, 1), r * m.pick(1.0, 1.25, 1.6, 1.9), "maple", 0.55, heart, flat=0.6)
        m.clump(c, r, 0.42, m.pick(16, 10, 6, 4), r * m.pick(0.86, 1.08, 1.45, 1.8), "maple", 1.0, heart, flat=0.45)
        m.shade_ball(c, r * 0.9, 0.42)
    return m


def bare(detail, seed):
    """Any broad-leaved tree in winter."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    a0 = seed * 1.7
    tall, wide, count = [(1.0, 1.0, 7), (1.25, 0.82, 8), (0.82, 1.25, 7)][(seed - 1) % 3]
    fork = turned(a0) * 0.18 + Z * 1.7 * tall
    top = turned(a0 + 2) * 0.2 + Z * 4.2 * tall
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.35), turned(a0) * 0.12 + Z * 1.0 * tall, fork, top], [0.40, 0.28, 0.225, 0.19, 0.045], "grey_bark")
    ends = [(top + Z * 0.2, 0.9)]
    for i in range(count):
        h = (i + 0.5) / count
        a = a0 + 2.4 * i + m.rng.uniform(-0.25, 0.25)
        root = fork + (top - fork) * h * 0.75
        reach = (1.75 - 0.75 * h) * wide * m.rng.uniform(0.85, 1.15)
        knee = root + turned(a) * reach * 0.5 + Z * (0.55 + 0.3 * h) * tall
        tip = root + turned(a + 0.3) * reach + Z * (1.35 + 0.35 * h) * tall
        n = m.pick(5, 4, 3, 3)
        m.limb([root, knee, tip] if m.detail < 3 else [root, tip], [0.095, 0.060, 0.022] if m.detail < 3 else [0.09, 0.03], "grey_bark", n, SEEN_AND_SHADOW, (0.05, 0.4), (0.8, 0.9))
        side = knee + turned(a - 0.9) * reach * 0.55 + Z * 0.75 * tall
        if m.detail < 2:
            m.limb([knee, side], [0.045, 0.014], "grey_bark", 3, SEEN_AND_SHADOW, (0.2, 0.5), (0.85, 0.9))
        ends += [(tip, 0.85), (side, 0.7)]
    for c, r in ends if m.detail < 3 else ends[:1] + ends[1::2]:
        m.clump(c, r * 0.38, 0.8, m.pick(4, 3, 2, 2), r * m.pick(1.9, 2.0, 2.3, 2.7), "twigs", 0.95, c - Z * 1.2, sway=0.4)
    return m


def bamboo(detail, seed):
    """A stand of tall stems that bend under their leaves."""
    m = Plant(detail, seed)
    count = m.pick(15, 11, 7, 4)
    for i in range(count):
        a, r = 2.4 * i, 1.55 * math.sqrt((i + 0.5) / count)
        foot = vec(math.cos(a) * r, math.sin(a) * r, 0)
        lean = unit(foot + m.rng.normal(0, 0.3, 3) * vec(1, 1, 0))
        tall = m.rng.uniform(6.5, 9.0)
        line = lambda f: foot + Z * tall * f + lean * (0.25 * f + 1.1 * f * f)
        steps = m.pick(5, 3, 2, 1)
        rings = [(line(k / steps) - Z * (0.2 if k == 0 else 0), 0.055 * (1 - 0.7 * k / steps) * m.pick(1, 1, 1.5, 2), 0.055 * (1 - 0.7 * k / steps) * m.pick(1, 1, 1.5, 2)) for k in range(steps + 1)]
        m.core(rings, "culm", m.pick(6, 4, 3, 3), SEEN_AND_SHADOW, 0.9, 0.9, leaf=0)
        for k in range(m.pick(8, 5, 3, 2)):
            f = 0.42 + 0.56 * (k + 0.5) / m.pick(8, 5, 3, 2)
            b = m.rng.uniform(0, math.tau)
            out = vec(math.cos(b), math.sin(b), -0.25)
            size = m.pick(1.35, 1.7, 2.4, 3.2)
            m.card(line(f) - out * size * 0.35, out * size, np.cross(Z, unit(out)) * size * 0.5, "bamboo", foot + Z * 2.5, 1.0, 0.65 + 0.4 * f, droop=0.35, shadow=m.pick(0.55, 0.55, 0))
    return m


def rock(detail, seed):
    """A boulder: a ball cut by planes, then roughened."""
    m = Plant(detail, seed)
    n, stacks = m.pick(18, 12, 8, 5), m.pick(11, 8, 5, 3)
    cuts = [(unit(m.rng.normal(0, 1, 3) + vec(0, 0, 0.25)), m.rng.uniform(0.55, 0.85)) for _ in range(13)]
    size = vec(1.0, m.rng.uniform(0.65, 0.95), m.rng.uniform(0.55, 0.80))
    wave = [(m.rng.normal(0, 1, 3) * f, m.rng.uniform(0, 6), h) for f, h in ((2.5, 0.05), (2.5, 0.05), (5, 0.025), (5, 0.025), (9, 0.012), (9, 0.012))]
    points = np.zeros((stacks + 1, n + 1, 3))
    for k in range(stacks + 1):
        for i in range(n + 1):
            b, a = math.pi * k / stacks, math.tau * (i % n) / n
            d = vec(math.sin(b) * math.cos(a), math.sin(b) * math.sin(a), -math.cos(b))
            r = min([1.0] + [h / max(np.dot(d, c), 1e-3) for c, h in cuts if np.dot(d, c) > 0.05])
            r += sum(h * math.sin(np.dot(w, d) + q) for w, q, h in wave)
            points[k, i] = d * r * size
    fold = lambda t: 1 - abs(t % 2 - 1)
    rows = []
    for k in range(stacks + 1):
        row = []
        for i in range(n + 1):
            du = points[k, (i + 1) % n] - points[k, (i - 1) % n]
            dv = points[min(k + 1, stacks), i] - points[max(k - 1, 0), i]
            normal = np.cross(du, dv)
            if np.linalg.norm(normal) < 1e-6:
                normal = points[k, i]
            row.append(m.vertex(points[k, i] + Z * 0.15, normal, m.at("rock", fold(2 * i / n), fold(1.5 * k / stacks)), SEEN_AND_SHADOW, 0, 0.55 + 0.45 * min(max(k / stacks * 2, 0), 1), 0, 1))
        rows.append(row)
    for a, b in zip(rows, rows[1:]):
        for i in range(n):
            m.faces.append((a[i], a[i + 1], b[i + 1], b[i]))
    return m


def crag(detail, seed):
    """Living rock that shows through the soil: slabs broken along the same
    beds, leaning on each other. About five metres across and two and a half
    high. The game makes cliffs of big ones."""
    m = Plant(detail, seed + 20)
    r = m.rng
    dip = r.uniform(0.18, 0.42) * vec(*(math.cos(seed * 2.2), math.sin(seed * 2.2), 0))
    slabs = [(vec(0, 0, 0), 1.25, 2.5)]
    for k in range([6, 7, 5][(seed - 1) % 3]):
        a = seed * 1.3 + k * 2.4 + r.uniform(-0.4, 0.4)
        far = r.uniform(1.0, 2.1) * (1.25 if k % 2 else 0.85)
        slabs.append((vec(math.cos(a) * far * 1.25, math.sin(a) * far * 0.75, 0), r.uniform(0.60, 1.15), 2.5 * (1.05 - far / 2.9) * r.uniform(0.65, 1.15)))
    detailed = []
    for at, wide, tall in slabs:
        n = 7
        corners = np.sort(r.uniform(0, 1, n) * 0.55 + np.arange(n)) / n * math.tau
        reach = r.uniform(0.72, 1.12, n)
        # Straight walls, a step, and a top that follows the beds.
        rows = [(-0.6, 1.10), (0.42 * r.uniform(0.8, 1.2), 1.0), (0.46, 0.88), (1.0, 0.78 * r.uniform(0.75, 1.1))]
        nick = r.uniform(-0.09, 0.09, (len(rows), n, 2))
        lift = r.uniform(-0.06, 0.06, n)
        detailed.append((at, wide, tall, corners, reach, rows, nick, lift, r.uniform(0.86, 1.08)))
    for at, wide, tall, corners, reach, rows, nick, lift, tone in detailed[: m.pick(9, 9, 6, 4)]:
        pick = m.pick(range(7), range(7), (0, 2, 3, 5), (0, 2, 4))
        rings = []
        for k in m.pick((0, 1, 2, 3), (0, 1, 2, 3), (0, 3), (0, 3)):
            f, shrink = rows[k]
            ring = []
            for i in pick:
                out = vec(math.cos(corners[i]), math.sin(corners[i]), 0) * reach[i] * wide * shrink + vec(*nick[k, i], 0) * wide
                z = tall * f if f > 0 else f
                p = at + out * vec(1.2, 0.9, 1) + dip * max(z, 0) * 0.5
                # The beds rise against the way they lean.
                ring.append(p + Z * (z + (np.dot(p - at, -dip) * 1.1 + lift[i]) * max(f, 0)))
            rings.append(ring)
        middle = at + Z * tall * 0.4
        def face(points):
            normal = np.cross(points[2] - points[0], points[-1] - points[1])
            if np.linalg.norm(normal) < 1e-6:
                return
            normal = unit(normal)
            c = sum(points) / len(points)
            soft = unit(normal + unit(c - middle) * 0.25)
            shade = lambda p: tone * min(0.52 + 0.40 * max(p[2], 0) / 1.4 + 0.12 * max(normal[2], 0), 1.0)
            turn = r.integers(4)
            place = [(0, 0), (1, 0), (1, 1), (0, 1)]
            if len(points) == 4:
                uvs = [place[(i + turn) % 4] for i in range(4)]
            else:
                uvs = [(0.5 + 0.48 * math.cos(math.tau * i / len(points)), 0.5 + 0.48 * math.sin(math.tau * i / len(points))) for i in range(len(points))]
            m.faces.append(tuple(m.vertex(p, soft, m.at("rock", *uv), SEEN_AND_SHADOW, 0, shade(p), 0, 1) for p, uv in zip(points, uvs)))
        for low, high in zip(rings, rings[1:]):
            for i in range(len(low)):
                j = (i + 1) % len(low)
                face([low[i], low[j], high[j], high[i]])
        face(rings[-1])
    return m


# Name: function and how many different ones. `Plant` in nature.rs has the same.
PLANTS = {
    "cedar": (cedar, 3),
    "pine": (pine, 3),
    "broadleaf": (broadleaf, 3),
    "bush": (bush, 1),
    "reeds": (reeds, 1),
    "rock": (rock, 3),
    "cherry": (cherry, 2),
    "bamboo": (bamboo, 1),
    "fern": (fern, 1),
    "sapling": (sapling, 2),
    "log": (log, 1),
    "stump": (stump, 1),
    "grass": (grass, 1),
    "flowers": (flowers, 1),
    "crag": (crag, 3),
    "maple": (maple, 2),
    "bare": (bare, 3),
}
