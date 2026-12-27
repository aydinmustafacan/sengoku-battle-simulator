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
# Both passes, only what the camera sees, only shadows.
SEEN_AND_SHADOW, SEEN, SHADOW = 0, 1, 2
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
                row.append(self.vertex(p, unit(p - heart) + Z * 0.35, self.at(region, u, v), SEEN, sway * (0.4 + 0.6 * v), shade * (0.72 + 0.28 * v), 1))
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

    def trunk(self, line, radii, region):
        n = self.pick(8, 6, 4, 3)
        keep = range(len(line)) if self.detail < 2 else (0, len(line) - 1)
        rings = [(line[k], radii[k], radii[k]) for k in keep]
        self.core(rings, region, n, SEEN_AND_SHADOW, 0.15, 0.85, leaf=0)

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


def cedar(detail, seed):
    """Sugi: a tall, narrow cone of drooping boughs."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    top, low, wide = 8.6, 1.5, 1.75
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.35), vec(0, 0, 3.0), vec(0, 0, 7.6)], [0.34, 0.23, 0.17, 0.03], "bark")
    reach = lambda z: wide * (1 - (z - low) / (top - low)) ** 0.75 + 0.05
    n = m.pick(9, 7, 6, 6)
    heights = m.pick((1.5, 2.3, 4.0, 6.0, 8.0), (1.5, 2.4, 4.6, 8.0), (1.4, 2.4, 8.3), (1.3, 2.2, 8.6))
    for passes, grow in ((SEEN, m.pick(0.50, 0.55, 0.62, 0.74)), (SHADOW, 0.80)):
        rings = [(Z * heights[0], 0.05, 0.05)] + [(Z * z, reach(z) * grow, reach(z) * grow) for z in heights[1:-1]] + [(Z * heights[-1], 0.02, 0.02)]
        m.core(rings, "dense", n, passes, 0.5, m.pick(0.55, 0.60, 0.70, 0.80), heart=Z * 2.5, rough=0.10)
    rows, per, size = m.pick(19, 12, 7, 5), m.pick(8, 7, 5, 4), m.pick(1.15, 1.35, 1.75, 2.3)
    for k in range(rows):
        f = (k + 0.5) / rows
        z = low + (top - low) * f ** 1.08
        for i in range(per if f < 0.8 else max(per - 2, 3)):
            a = math.tau * (i + 0.5 * (k % 2)) / per + m.rng.uniform(-0.25, 0.25)
            out = vec(math.cos(a), math.sin(a), 0)
            length = reach(z) * m.rng.uniform(0.92, 1.18) * m.pick(1.05, 1.08, 1.15, 1.25)
            half = np.cross(Z, out) * length * 0.42 * size + 0.12 * np.cross(Z, out)
            half = half + Z * np.linalg.norm(half) * m.rng.uniform(-0.55, 0.55)
            lit = 0.72 + 0.30 * f
            m.card(Z * (z + 0.15), out * length + Z * length * (0.10 + 0.5 * f), half, "cedar", Z * (z - 1.6), 0.7, lit, droop=length * 0.62, shadow=m.pick(0.6, 0.6, 0))
    # The leader.
    for a in (0.3, 0.3 + math.pi / 2)[: m.pick(2, 2, 1, 1)]:
        m.card(Z * (top - 1.1), Z * 1.5, vec(math.cos(a), math.sin(a), 0) * 0.42, "cedar", Z * 4, 1.0, 1.0)
    return m


def pine(detail, seed):
    """Akamatsu: a bent red trunk that carries flat pads of needles."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    turn = lambda a: vec(math.cos(a), math.sin(a), 0)
    a0 = seed * 2.1
    line = [vec(0, 0, -0.3), vec(0, 0, 0.4), turn(a0) * 0.35 + Z * 2.0, turn(a0) * 0.10 + Z * 3.5, turn(a0 + 2.5) * 0.3 + Z * 5.0]
    m.trunk(line, [0.32, 0.22, 0.17, 0.13, 0.06], "pine_bark")
    pads = [(line[4] + Z * 0.35, 1.25), (turn(a0 + 0.4) * 1.25 + Z * 3.35, 1.10), (turn(a0 + 2.6) * 1.35 + Z * 3.95, 1.15), (turn(a0 + 4.4) * 1.20 + Z * 3.0, 1.0), (turn(a0 + 5.4) * 0.95 + Z * 4.5, 0.95)]
    for c, r in pads:
        if m.detail < 2:
            # The bough that holds the pad.
            root = line[3] * 0.6 + line[2] * 0.4 if c[2] < 4.2 else line[3]
            d, n = c - Z * 0.2 - root, 4
            side = unit(np.cross(d, Z)) * 0.06
            up = unit(np.cross(side, d)) * 0.06
            ends = [[m.vertex(p + side * x + up * y, side * x + up * y, m.at("pine_bark", (x + y + 2) / 4, k), SEEN, 0.2 * k, 0.6, 0) for x, y in ((1, 1), (-1, 1), (-1, -1), (1, -1), (1, 1))] for k, p in enumerate((root, c - Z * 0.2))]
            m.faces += [(ends[0][i], ends[0][i + 1], ends[1][i + 1], ends[1][i]) for i in range(n)]
        m.ball(c, r * m.pick(0.68, 0.72, 0.85, 0.98), 0.30, m.pick(0.5, 0.55, 0.7, 0.85))
        m.clump(c, r * 0.92, 0.34, m.pick(20, 12, 6, 3), r * m.pick(0.85, 1.05, 1.5, 2.1), "pine", 1.0, c - Z * r * 0.7, flat=0.45)
    return m


def broadleaf(detail, seed):
    """Oak and the like: a short trunk under a few round masses of leaves."""
    m = Plant(detail, seed)
    m.rough_phase = seed
    turn = lambda a: vec(math.cos(a), math.sin(a), 0)
    a0 = seed * 1.7
    m.trunk([vec(0, 0, -0.3), vec(0, 0, 0.4), turn(a0) * 0.15 + Z * 1.6, turn(a0) * 0.1 + Z * 3.4], [0.40, 0.26, 0.20, 0.10], "bark")
    heart = Z * 2.9
    for k, (c, r) in enumerate([(Z * 4.25, 1.45), (turn(a0) * 1.05 + Z * 3.25, 1.30), (turn(a0 + 2.2) * 1.10 + Z * 3.45, 1.25), (turn(a0 + 4.1) * 1.05 + Z * 3.05, 1.30)]):
        m.ball(c, r * m.pick(0.74, 0.78, 0.88, 1.0), 0.84, m.pick(0.45, 0.5, 0.65, 0.8))
        m.clump(c, r * 0.94, 0.86, m.pick(34, 19, 9, 5), r * m.pick(0.66, 0.86, 1.25, 1.8), "leaves", 1.0, heart)
    return m


def bush(detail, seed):
    m = Plant(detail, seed)
    m.rough_phase = seed
    for c, r in ((vec(0.15, 0, 0.30), 0.62), (vec(-0.42, 0.25, 0.20), 0.45)):
        m.ball(c, r * m.pick(0.70, 0.75, 0.9, 1.05), 0.80, m.pick(0.45, 0.5, 0.65, 0.8))
        m.clump(c, r * 0.95, 0.85, m.pick(16, 9, 4, 2), r * m.pick(0.85, 1.1, 1.5, 1.5), "leaves", 0.95, c - Z * 0.4, sway=0.3)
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


# Name: function and how many different ones. The order is `Plant` in nature.rs.
PLANTS = {"cedar": (cedar, 2), "pine": (pine, 2), "broadleaf": (broadleaf, 2), "bush": (bush, 1), "reeds": (reeds, 1), "rock": (rock, 3), "cherry": (cherry, 2), "bamboo": (bamboo, 1)}
