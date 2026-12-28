"""Farmhouses, shrines and what armies leave standing around, at four levels of
detail. They use the atlas and the vertex layout of the plants (nature.py).
Everything faces +y."""
import math

import numpy as np

from nature import SEEN, SEEN_AND_SHADOW, Plant, Z
from shapes import vec

X, Y = vec(1, 0, 0), vec(0, 1, 0)


def walls(m, w, d, low, high, region="plaster", at=vec(0, 0, 0)):
    """Four walls of half width w and half depth d."""
    p = lambda x, y, z: at + vec(x * w, y * d, z)
    for a, b in (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1))):
        long = 1.0 if a[1] == b[1] else 0.5
        m.panel(p(*a, low), p(*b, low), p(*b, high), p(*a, high), region, uv=(0, 0, long, 1), shade=(0.75, 0.62))


def slope(m, at, low, high, region, v):
    """A strip of roof that narrows from half width `low` to `high`. Straw and
    tiles run straight up it at one scale, mirrored every few metres."""
    wide = m.pick(2.8, 2.8, 2.8, 20.0)
    for side in (1, -1):
        for k in range(math.ceil(low / wide)):
            a, b = k * wide, (k + 1) * wide
            corners = [(a, 0), (min(b, low), 0), (min(b, high), 1), (min(a, high), 1)]
            points = [at(side * x, up) for x, up in corners]
            n = np.cross(at(1, 0) - at(0, 0), at(0, 1) - at(0, 0))
            n = n / np.linalg.norm(n)
            fold = lambda x: (x - a) / wide if k % 2 else 1 - (x - a) / wide
            face = [m.vertex(p, n, m.at(region, min(max(fold(x), 0), 1), v[up]), SEEN_AND_SHADOW, 0, 1.0, 0) for p, (x, up) in zip(points, corners)]
            m.faces.append(tuple(face if side > 0 else reversed(face)))


def hip_roof(m, w, d, eave, ridge_w, ridge, region, at=vec(0, 0, 0), sag=0.0, thick=0.35):
    """Four slopes that meet in a ridge along x, hollow by `sag`."""
    rows = m.pick(4, 3, 2, 1) if sag else 1
    def ring(f):
        k = f - sag * math.sin(math.pi * f)
        return w + (ridge_w - w) * f, d * (1 - f), eave + (ridge - eave) * k
    for i in range(rows):
        (w0, d0, z0), (w1, d1, z1) = ring(i / rows), ring((i + 1) / rows)
        v = (i / rows, (i + 1) / rows)
        for s in (1, -1):
            slope(m, lambda x, up: at + vec(-s * x, s * (d0, d1)[up], (z0, z1)[up]), w0, w1, region, v)
            slope(m, lambda y, up: at + vec(s * (w0, w1)[up], s * y, (z0, z1)[up]), d0, d1, region, v)
    # The cut edge of the thatch, and the dark underneath.
    lip = [vec(w, d, 0), vec(-w, d, 0), vec(-w, -d, 0), vec(w, -d, 0)]
    inner = [p * vec(0.94, 0.92, 1) - Z * thick for p in lip]
    for k in range(4):
        j = (k + 1) % 4
        m.panel(at + inner[k] + Z * eave, at + inner[j] + Z * eave, at + lip[j] + Z * eave, at + lip[k] + Z * eave, region, uv=(0, 0, 1, 0.06), shade=(0.45, 0.65))
    if m.detail < 3:
        m.panel(*(at + p + Z * eave for p in reversed(inner)), "dark", passes=SEEN)


def farmhouse(detail, seed):
    """Minka: clay walls under a steep roof of thatch."""
    m = Plant(detail, seed)
    big = seed == 1
    w, d, eave, ridge = (5.2, 3.3, 2.75, 7.0) if big else (3.9, 2.8, 2.5, 5.9)
    m.block(vec(0, 0, 0.0), X * (w + 0.35), Y * (d + 0.35), Z * 0.32, "stone", shade=(0.6, 0.8))
    walls(m, w, d, 0.3, 2.7)
    hip_roof(m, w + 1.15, d + 1.2, eave, w * 0.52, ridge, "thatch", sag=0.07)
    # The ridge, held down by crossed logs.
    m.block(vec(0, 0, ridge + 0.02), X * w * 0.58, Y * 0.34, Z * 0.20, "thatch", shade=(0.7, 1.05))
    if m.detail < 2:
        for k in range(5 if big else 4):
            x = w * 0.5 * (2 * k / (4 if big else 3) - 1)
            for s in (1, -1):
                lean = vec(0, s * 0.55, 0.62)
                m.block(vec(x, -s * 0.10, ridge + 0.12), X * 0.07, vec(0, 0.62, -s * 0.55) * 0.10, lean, "beam", shade=(0.8, 1.0))
    if m.detail < 3:
        # Front: an open doorway, paper screens and a veranda.
        f = d + 0.02
        door = w * 0.45
        m.panel(vec(door + 0.9, f, 0.3), vec(door - 0.9, f, 0.3), vec(door - 0.9, f, 2.25), vec(door + 0.9, f, 2.25), "dark")
        for k in range(2):
            x = -w * 0.12 - k * w * 0.42
            m.panel(vec(x + w * 0.20, f, 0.62), vec(x - w * 0.20, f, 0.62), vec(x - w * 0.20, f, 2.2), vec(x + w * 0.20, f, 2.2), "shoji", shade=(0.75, 0.65))
        m.block(vec(-w * 0.34, d + 0.55, 0.55), X * w * 0.5, Y * 0.55, Z * 0.06, "planks", shade=(0.6, 0.95), bottom=True)
        for x in (-w * 0.98, w * 0.98):
            for y in (d + 0.95,):
                m.block(vec(x, y, 1.4), X * 0.09, Y * 0.09, Z * 1.35, "beam", shade=(0.8, 0.6))
        m.panel(vec(-w * 0.3, -f, 0.9), vec(w * 0.1, -f, 0.9), vec(w * 0.1, -f, 2.0), vec(-w * 0.3, -f, 2.0), "planks", shade=(0.7, 0.6))
    if m.detail == 0:
        # Firewood under the eaves, and a tub.
        for k in range(8):
            m.block(vec(-w - 0.45, -d * 0.5 + 0.28 * (k % 4), 0.45 + 0.24 * (k // 4)), X * 0.40, Y * 0.12, Z * 0.11, "beam", shade=(0.6, 0.9))
        m.core([(vec(w + 0.6, d * 0.3, 0.0), 0.36, 0.36), (vec(w + 0.6, d * 0.3, 0.62), 0.42, 0.42), (vec(w + 0.6, d * 0.3, 0.60), 0.02, 0.02)], "planks", 9, 0, 0, 0.8, leaf=0)
    return m


def ruin(detail, seed):
    """What a fire leaves of a farmhouse: posts, a few beams, scorched stumps of
    wall and the roof in a heap between them."""
    m = Plant(detail, seed)
    big = seed == 1
    rng = np.random.default_rng(seed + 90)
    w, d = (5.2, 3.3) if big else (3.9, 2.8)
    m.block(vec(0, 0, 0.0), X * (w + 0.35), Y * (d + 0.35), Z * 0.32, "stone", shade=(0.5, 0.65))
    # The walls, broken off at any height.
    parts = m.pick(7, 5, 3, 2)
    for a, b in (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1))):
        a, b = vec(a[0] * w, a[1] * d, 0), vec(b[0] * w, b[1] * d, 0)
        tops = rng.uniform(0.2, 1.0) + rng.uniform(-0.25, 0.55, parts + 1).cumsum() * 0.8 % 1.5 + 0.32
        for k in range(parts):
            p, q = a + (b - a) * k / parts, a + (b - a) * (k + 1) / parts
            face = [p + Z * 0.3, q + Z * 0.3, q + Z * tops[k + 1], p + Z * tops[k]]
            uv = (k / parts, 0, (k + 1) / parts, 0.6)
            m.panel(*face, "plaster", uv=uv, shade=(0.35, 0.20))
            m.panel(*(face[i] for i in (1, 0, 3, 2)), "dark", uv=uv)
    # The timber frame: some posts whole, some burnt short, one or two leaning.
    posts = [(x, y) for x in np.linspace(-w, w, 4) for y in (-d, d)]
    for k, (x, y) in enumerate(posts):
        h = [3.0, 1.3, 2.7, 2.1, 3.1, 0.9, 2.5, 2.9][(k + 3 * seed) % 8]
        lean = vec(rng.uniform(-0.10, 0.10), rng.uniform(-0.10, 0.10), 1.0)
        m.block(vec(x, y, 0.3) + lean * h / 2, X * 0.10, Y * 0.10, lean * h / 2, "beam", shade=(0.45, 0.30))
    beams = [(vec(-w * 0.5, -d, 2.75), vec(w * 0.36, 0, 0.10)), (vec(w * 0.55, d * 0.3, 1.5), vec(0.5, d * 0.75, 1.15)), (vec(-w * 0.45, 0.2, 1.35), vec(w * 0.45, 0.6, 0.85)), (vec(w * 0.1, -0.6, 1.2), vec(-0.7, 1.9, 0.75)), (vec(-w * 0.75, 0.9, 1.1), vec(0.35, -2.0, 0.65)), (vec(w * 0.72, -1.0, 0.95), vec(1.5, 0.9, 0.35))]
    for c, half in beams[: m.pick(6, 6, 4, 3)]:
        side = np.cross(half, Z)
        side = side / np.linalg.norm(side)
        up = np.cross(side, half)
        m.block(c, side * 0.09, up / np.linalg.norm(up) * 0.10, half, "beam", shade=(0.35, 0.50), bottom=True)
    # The thatch came down in the middle.
    n = m.pick(18, 12, 8, 6)
    m.core([(vec(0, 0, 0.30), w * 0.93, d * 0.93), (vec(0.2, 0.1, 0.85), w * 0.70, d * 0.72), (vec(0.3, 0, 1.25), w * 0.40, d * 0.42), (vec(0.2, 0, 1.45), 0.05, 0.05)], "thatch", n, SEEN_AND_SHADOW, 0, 0.45, rough=0.22, leaf=0)
    if m.detail < 2:
        for _ in range(m.pick(16, 7)):
            a, r = rng.uniform(0, 2 * math.pi), rng.uniform(1.02, 1.5)
            c, t = vec(math.cos(a) * w * r, math.sin(a) * (d + 1) * r, 0.06), rng.uniform(0, math.pi)
            m.block(c, vec(math.cos(t), math.sin(t), 0.05) * rng.uniform(0.25, 0.9), vec(-math.sin(t), math.cos(t), 0) * 0.06, Z * 0.06, "beam", shade=(0.3, 0.45))
    return m


def shrine(detail, seed):
    """A small hokora on a stone platform, its beams painted vermilion."""
    m = Plant(detail, seed)
    m.block(vec(0, 0, 0.25), X * 3.0, Y * 2.7, Z * 0.35, "stone", shade=(0.6, 0.9))
    m.block(vec(0, 0, 0.95), X * 2.2, Y * 1.9, Z * 0.10, "planks", shade=(0.7, 1.0), bottom=True)
    walls(m, 1.7, 1.4, 1.0, 3.0, "planks")
    if m.detail < 3:
        for x in (-2.0, 2.0) if m.detail == 2 else (-2.0, -0.75, 0.75, 2.0):
            for y in (1.7, -1.7):
                m.block(vec(x, y, 1.85), X * 0.10, Y * 0.10, Z * 1.30, "vermilion", shade=(1.0, 0.75))
        for y in (1.7, -1.7):
            m.block(vec(0, y, 3.05), X * 2.25, Y * 0.10, Z * 0.13, "vermilion", shade=(0.7, 0.7), bottom=True)
        m.panel(vec(0.7, 1.43, 1.05), vec(-0.7, 1.43, 1.05), vec(-0.7, 1.43, 2.7), vec(0.7, 1.43, 2.7), "shoji", shade=(0.8, 0.65))
        for k in range(3):
            m.block(vec(0, 2.05 + 0.32 * k, 0.86 - 0.22 * k), X * 0.95, Y * 0.17, Z * 0.10, "planks", shade=(0.6, 1.0))
    # A gable roof that flattens towards the eaves, longer in front.
    rows = m.pick(5, 4, 2, 2)
    line = lambda f, s: vec(0, s * (0.02 + (2.9 if s > 0 else 2.4) * f), 4.85 - 1.75 * f ** 0.72)
    for s in (1, -1):
        for k in range(rows):
            top, low = line(k / rows, s), line((k + 1) / rows, s)
            m.panel(low + X * 2.9 * s, low - X * 2.9 * s, top - X * 2.9 * s, top + X * 2.9 * s, "tiles", uv=(0, 1 - (k + 1) / rows, 1, 1 - k / rows))
            if m.detail < 3:
                m.panel(low - X * 2.85 * s - Z * 0.16, low + X * 2.85 * s - Z * 0.16, top + X * 2.85 * s - Z * 0.16, top - X * 2.85 * s - Z * 0.16, "planks", shade=(0.5, 0.4), passes=SEEN)
        low = line(1, s)
        m.panel(low + X * 2.9 * s - Z * 0.16, low - X * 2.9 * s - Z * 0.16, low - X * 2.9 * s, low + X * 2.9 * s, "vermilion", shade=(0.8, 0.8))
    for s in (1, -1):
        m.panel(vec(s * 1.72, -1.4 * s, 3.0), vec(s * 1.72, 1.4 * s, 3.0), vec(s * 1.72, 0.1, 4.7), vec(s * 1.72, -0.1, 4.7), "plaster", uv=(0, 0, 0.5, 1), shade=(0.6, 0.55))
        if m.detail < 2:
            for t in (1, -1):
                # Chigi: crossed finials.
                m.block(vec(s * 2.55, t * 0.12, 5.12), X * 0.05, vec(0, 0.08, 0), vec(0, t * 0.42, 0.50), "vermilion")
    m.block(vec(0, 0, 4.92), X * 3.0, Y * 0.16, Z * 0.14, "beam")
    return m


def torii(detail, seed):
    """The gate to a shrine, wide enough for a road."""
    m = Plant(detail, seed)
    n = m.pick(12, 8, 6, 4)
    for s in (1, -1):
        foot, head = vec(s * 2.75, 0, -0.2), vec(s * 2.45, 0, 5.3)
        m.core([(foot, 0.27, 0.27), (foot + (head - foot) * 0.13, 0.27, 0.27)], "dark", n, 0, 0, 1.0, leaf=0)
        m.core([(foot + (head - foot) * 0.13, 0.24, 0.24), (head, 0.20, 0.20)], "vermilion", n, 0, 0, 1.0, leaf=0)
    m.block(vec(0, 0, 4.25), X * 3.35, Y * 0.12, Z * 0.18, "vermilion", bottom=True)
    if m.detail < 2:
        m.block(vec(0, 0, 4.82), X * 0.24, Y * 0.09, Z * 0.40, "dark")
    # The lintels rise towards their ends.
    steps = m.pick(8, 6, 4, 2)
    rise = lambda x: 0.42 * (abs(x) / 3.9) ** 2.2
    for low, high, half, wide, region in ((5.25, 5.55, 3.6, 0.20, "vermilion"), (5.55, 5.80, 3.95, 0.30, "dark")):
        for k in range(steps):
            a, b = -half + 2 * half * k / steps, -half + 2 * half * (k + 1) / steps
            p = lambda x, y, z: vec(x, y * wide, z + rise(x))
            m.panel(p(b, 1, low), p(a, 1, low), p(a, 1, high), p(b, 1, high), region)
            m.panel(p(a, -1, low), p(b, -1, low), p(b, -1, high), p(a, -1, high), region)
            m.panel(p(a, -1, high), p(b, -1, high), p(b, 1, high), p(a, 1, high), region)
            m.panel(p(a, 1, low), p(b, 1, low), p(b, -1, low), p(a, -1, low), region, shade=(0.6, 0.6))
        for s in (1, -1):
            m.panel(vec(s * half, -s * wide, low + rise(half)), vec(s * half, s * wide, low + rise(half)), vec(s * half, s * wide, high + rise(half)), vec(s * half, -s * wide, high + rise(half)), region)
    return m


def pole(m, a, b, thick, region, n=5, shade=(0.8, 0.8)):
    """A round stick between two points."""
    m.limb([a, b], [thick, thick * 0.85], region, n, 0, (0, 0), shade)


def broken_fence(m):
    """The same fence after a company went through it."""
    r = np.random.default_rng(9)
    n = m.pick(5, 4, 3, 3)
    for k in range(5):
        x, lean = -3 + 1.5 * k, vec(r.uniform(-0.3, 0.3), r.uniform(-1.1, 0.4), 0)
        tall = (1.2, 0.5, 0.35, 0.75, 1.15)[k]
        pole(m, vec(x, 0, -0.2), vec(x, 0, tall) + lean * tall * 0.7, 0.055 * m.pick(1, 1, 1.2, 1.6), "culm", n)
    # Rails, down at one end.
    for a, b in ((vec(-3.0, -0.1, 0.95), vec(-1.1, -0.9, 0.10)), (vec(-1.4, -1.0, 0.06), vec(1.3, -0.7, 0.08)), (vec(3.0, 0, 0.90), vec(1.2, 0.7, 0.07)), (vec(-0.6, 0.6, 0.05), vec(1.9, 0.35, 0.07))):
        pole(m, a, b, 0.04 * m.pick(1, 1, 1.3, 2.0), "culm", n)
    # Slats lie about.
    for k in range(m.pick(13, 8, 0, 0)):
        c, a = vec(r.uniform(-2.7, 2.7), r.uniform(-1.3, 0.8), 0.05), r.uniform(0, math.pi)
        along = vec(math.cos(a), math.sin(a), r.uniform(-0.05, 0.12)) * r.uniform(0.3, 0.55)
        m.block(c, along, np.cross(Z, along) / np.linalg.norm(along) * 0.05, Z * 0.012, "culm", shade=(0.6, 1.0))
    return m


def fence(detail, seed):
    """Six metres of bamboo fence along x; `seed` 2: what is left of one."""
    m = Plant(detail, seed)
    if seed == 2:
        return broken_fence(m)
    if m.detail == 3:
        for z in (0.35, 0.95):
            m.block(vec(0, 0, z), X * 3.05, Y * 0.04, Z * 0.06, "culm")
        return m
    for k in range(5):
        m.core([(vec(-3 + 1.5 * k, 0, -0.2), 0.055, 0.055), (vec(-3 + 1.5 * k, 0, 1.25), 0.05, 0.05)], "culm", m.pick(6, 4, 3), 0, 0, 0.8, leaf=0)
    for z in (0.35, 0.95):
        m.block(vec(0, 0.05, z), X * 3.05, Y * 0.025, Z * 0.035, "culm")
    if m.detail < 2:
        n = m.pick(17, 9)
        for k in range(n):
            x = -2.85 + 5.7 * k / (n - 1)
            m.block(vec(x, -0.03, 0.62), X * m.pick(0.05, 0.09), Y * 0.015, vec(0.04 * math.sin(k * 2.1), 0, 0.56), "culm", shade=(0.6, 1.0))
    return m


def curtain(detail, seed):
    """Jinmaku: cloth screens around a general's camp, open towards +y.
    The bands and crests have the clan's colour; one model per crest."""
    m = Plant(detail, seed)
    high, bands = 2.5, 5
    corners = [vec(8, 5, 0), vec(8, -5, 0), vec(-8, -5, 0), vec(-8, 5, 0)]
    for a, b in zip(corners, corners[1:]):
        length = np.linalg.norm(b - a)
        spans = round(length / (3.2 if length > 12 else 3.34))
        along = (b - a) / spans
        inward = np.cross(along, Z) * (1 if np.dot(np.cross(along, Z), -a) > 0 else -1)
        inward = inward / np.linalg.norm(inward)
        cols = m.pick(6, 3, 1, 1)
        for i in range(spans + (np.allclose(b, corners[-1]))):
            p = a + along * i
            if m.detail < 3:
                m.block(p + Z * 1.35, X * 0.04, Y * 0.04, Z * 1.5, "beam")
        for i in range(spans):
            start = a + along * i
            def at(u, v):
                # Hangs in folds between the poles and bellies in the wind.
                belly = math.sin(math.pi * u) * (0.10 + 0.16 * (1 - v)) + 0.035 * math.sin(u * 19) * (1 - v)
                return start + along * u + inward * belly + Z * (0.18 + (high - 0.18) * v - 0.09 * math.sin(math.pi * u) * v)
            for r in range(bands):
                clan = 1.0 if r % 2 else 0.0
                for c in range(cols):
                    u0, u1, v0, v1 = c / cols, (c + 1) / cols, r / bands, (r + 1) / bands
                    n = np.cross(at(u1, v0) - at(u0, v0), Z)
                    m.panel(at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1), "cloth", uv=(u0, v0, u1, v1), leaf=clan, sway=0.35 * (1 - v0), shade=(0.85, 0.95), normal=n + Z * 0.5)
            if m.detail < 3:
                for side in (1, -1):
                    out = inward * 0.03 * side
                    q = [at(u, v) + out for u, v in ((0.30, 0.26), (0.70, 0.26), (0.70, 0.80), (0.30, 0.80))]
                    if side < 0:
                        q = [q[1], q[0], q[3], q[2]]
                    m.panel(*q, "stars" if seed == 1 else "coins", leaf=1.0, passes=SEEN, normal=inward * side + Z * 0.5)
    return m


def lantern(detail, seed):
    """A stone lantern beside the way to a shrine."""
    m = Plant(detail, seed)
    n = m.pick(6, 6, 4, 4)
    rings = [(0.0, 0.34), (0.16, 0.34), (0.18, 0.15), (0.92, 0.13), (0.98, 0.30), (1.10, 0.30), (1.12, 0.20), (1.46, 0.20), (1.48, 0.46), (1.72, 0.16), (1.80, 0.07), (1.95, 0.0)]
    rings = [rings[i] for i in m.pick(range(12), (0, 2, 3, 5, 7, 8, 11), (0, 3, 5, 8, 11), (0, 8, 11))]
    m.core([(Z * z, r, r) for z, r in rings], "stone", n, 0, 0, 0.95, leaf=0)
    return m


def campfire(detail, seed):
    """Logs in a ring of stones. The game adds the flames."""
    m = Plant(detail, seed)
    for k in range(m.pick(9, 7, 0, 0)):
        a = math.tau * k / m.pick(9, 7, 1, 1)
        c = vec(math.cos(a) * 0.72, math.sin(a) * 0.72, 0.07)
        m.core([(c - Z * 0.1, 0.13, 0.13), (c, 0.17, 0.15), (c + Z * 0.13, 0.0, 0.0)], "stone", 5, 0, 0, 0.8, leaf=0)
    for k in range(m.pick(6, 5, 4, 3)):
        a = math.tau * k / m.pick(6, 5, 4, 3) + 0.3
        foot, tip = vec(math.cos(a) * 0.55, math.sin(a) * 0.55, 0.02), vec(-math.cos(a) * 0.06, -math.sin(a) * 0.06, 0.62)
        side = vec(-math.sin(a), math.cos(a), 0) * 0.06
        m.block((foot + tip) / 2, side, np.cross(side, tip - foot) / np.linalg.norm(tip - foot), (tip - foot) / 2, "beam", shade=(0.7, 0.35))
    return m


def stack(detail, seed):
    """Rice straw drying around a pole."""
    m = Plant(detail, seed)
    n = m.pick(12, 8, 6, 5)
    m.rough_phase = seed
    m.core([(vec(0, 0, 0), 0.95, 0.95), (vec(0, 0, 1.1), 1.02, 1.02), (vec(0, 0, 1.35), 1.12, 1.12), (vec(0, 0, 2.5), 0.10, 0.10), (vec(0, 0, 2.7), 0.0, 0.0)], "thatch", n, 0, 0, 1.0, rough=0.05, leaf=0)
    return m


def palisade(detail, seed):
    """Four metres of umabo-saku along x: stakes lashed to rails, against horses.
    Its front, where the points lean, is +y. `seed` 3: after an assault."""
    battered = seed == 3
    m = Plant(detail, seed)
    r = np.random.default_rng(seed + 40)
    n = m.pick(10, 8, 5, 3)
    for k in range(n):
        x = -2.0 + 4.0 * (k + 0.5) / n + r.uniform(-0.05, 0.05)
        lean, tall = vec(r.uniform(-0.05, 0.05), 0.16, 0), r.uniform(1.62, 1.92)
        thick = r.uniform(0.045, 0.062) * m.pick(1.0, 1.1, 1.5, 2.2)
        if battered:
            # Some snapped, some pushed over.
            fate = (k * 7 + 3) % 10
            tall *= 0.45 if fate < 3 else 1
            lean = lean + vec(r.uniform(-0.25, 0.25), -0.55 * (fate in (4, 8)), 0)
        foot, top = vec(x, 0, -0.35), vec(x, 0, tall) + lean
        sides = m.pick(6, 5, 4, 3)
        m.core([(foot, thick, thick), (top, thick * 0.85, thick * 0.85), (top + Z * 0.17, 0.0, 0.0)], "beam", sides, 0, 0, 1.35, leaf=0)
    for z, y in ((0.55, 0.12), (1.22, 0.19)):
        rail = m.pick(1.0, 1.0, 1.4, 2.0)
        if battered and z > 1:
            # Broken in the middle, one half hanging down.
            m.block(vec(-1.25, y, z - 0.06), vec(0.83, 0, 0.05), Y * 0.045 * rail, Z * 0.05 * rail, "planks", shade=(0.7, 1.1))
            m.block(vec(1.10, y + 0.08, z - 0.38), vec(0.92, 0.05, 0.40), Y * 0.045 * rail, Z * 0.05 * rail, "planks", shade=(0.7, 1.1))
            continue
        m.block(vec(0, y, z), X * 2.08, Y * 0.045 * rail, Z * 0.05 * rail, "planks", shade=(0.7, 1.1))
    if battered:
        for k in range(m.pick(6, 4, 0, 0)):
            a = r.uniform(0, math.pi)
            along = vec(math.cos(a), math.sin(a), 0.04) * r.uniform(0.25, 0.6)
            pole(m, vec(r.uniform(-1.8, 1.8), r.uniform(0.3, 1.2), 0.05) - along, vec(r.uniform(-1.8, 1.8), r.uniform(0.3, 1.2), 0.06) + along * 0.1, 0.045, "beam", m.pick(5, 4))
    if m.detail < 3:
        # Props behind, that take the weight of a horse.
        for x in (-1.1, 1.1):
            foot, top = vec(x, -1.05, -0.2), vec(x, 0.08, 1.30)
            d = top - foot
            m.block((foot + top) / 2, X * 0.05, np.cross(X, d) / np.linalg.norm(d) * 0.05, d / 2, "beam", shade=(0.6, 0.9))
    if m.detail < 2:
        # Rope where the stakes cross the rails.
        for k in range(0, n, 2):
            x = -2.0 + 4.0 * (k + 0.5) / n
            for z, y in ((0.55, 0.08), (1.22, 0.15))[: 1 if battered else 2]:
                m.block(vec(x, y, z), X * 0.075, Y * 0.085, Z * 0.045, "thatch", shade=(0.6, 0.9))
    return m


def bridge(detail, seed):
    """Two metres of a wooden bridge along y and four wide: the middle of it, or
    (`seed` 2) its right edge with the rail. The deck lies at 0."""
    m = Plant(detail, seed)
    r = np.random.default_rng(seed + 60)
    n = m.pick(6, 6, 2, 1)
    for k in range(n):
        y, half = -1 + (k + 0.5) * 2 / n, 1.0 / n
        drop = r.uniform(0, 0.025) if detail < 2 else 0
        m.block(vec(0, y, -0.06 - drop), X * 2.0, Y * (half - (0.012 if detail < 2 else 0)), Z * 0.06, "planks", shade=(0.55, r.uniform(0.85, 1.0)), bottom=detail < 3)
    for x in (-1.3, 1.3):
        m.block(vec(x, 0, -0.29), X * 0.13, Y * 1.03, Z * 0.17, "beam", shade=(0.5, 0.7), bottom=detail < 3)
    if seed == 2:
        m.block(vec(1.9, 0, 0.09), X * 0.10, Y * 1.02, Z * 0.09, "beam", shade=(0.6, 0.95))
        m.block(vec(1.9, 0, 0.95), X * 0.07, Y * 1.03, Z * 0.06, "vermilion", shade=(0.7, 0.95), bottom=True)
        m.block(vec(1.9, 0, 0.55), X * 0.045, Y * 1.03, Z * 0.04, "vermilion", shade=(0.7, 0.9), bottom=detail < 2)
        m.block(vec(1.9, 0, 0.5), X * 0.085, Y * 0.085, Z * 0.55, "vermilion", shade=(0.65, 0.95))
        if m.detail < 2:
            m.core([(vec(1.9, 0, 1.05), 0.10, 0.10), (vec(1.9, 0, 1.14), 0.12, 0.12), (vec(1.9, 0, 1.24), 0.07, 0.07), (vec(1.9, 0, 1.32), 0.0, 0.0)], "dark", m.pick(8, 6), 0, 0, 1.0, leaf=0)
    return m


def pier(detail, seed):
    """Posts and a crossbeam under a bridge, four metres of its width along x.
    Its top is at 0."""
    m = Plant(detail, seed)
    for x in (-1.3, 1.3):
        m.core([(vec(x, 0, -5.0), 0.17, 0.17), (vec(x, 0, -0.45), 0.16, 0.16)], "bark", m.pick(8, 6, 4, 3), 0, 0, 0.7, leaf=0)
    m.block(vec(0, 0, -0.58), X * 2.05, Y * 0.15, Z * 0.14, "beam", shade=(0.5, 0.7), bottom=detail < 3)
    return m


def earth_wall(detail, seed):
    """Four metres of dobei along x: rammed clay under a little roof of tiles."""
    m = Plant(detail, seed)
    m.block(vec(0, 0, 0.0), X * 2.0, Y * 0.30, Z * 0.30, "stone", shade=(0.6, 0.85))
    m.block(vec(0, 0, 1.0), X * 2.0, Y * 0.21, Z * 0.72, "mud_wall", shade=(0.85, 0.75))
    for s in (1, -1):
        m.panel(vec(s * 2.03, s * 0.52, 1.66), vec(-s * 2.03, s * 0.52, 1.66), vec(-s * 2.03, 0, 1.98), vec(s * 2.03, 0, 1.98), "tiles", uv=(0, 0, 1, 0.25))
        if m.detail < 2:
            m.panel(vec(-s * 2.03, s * 0.52, 1.64), vec(s * 2.03, s * 0.52, 1.64), vec(s * 2.03, s * 0.2, 1.70), vec(-s * 2.03, s * 0.2, 1.70), "planks", shade=(0.5, 0.4), passes=SEEN)
        m.panel(vec(s * 2.02, -s * 0.5, 1.66), vec(s * 2.02, s * 0.5, 1.66), vec(s * 2.02, 0.02 * s, 1.97), vec(s * 2.02, -0.02 * s, 1.97), "mud_wall", shade=(0.6, 0.6))
    if m.detail < 3:
        m.block(vec(0, 0, 1.99), X * 2.05, Y * 0.10, Z * 0.06, "tiles", shade=(0.8, 1.0))
    return m


def storehouse(detail, seed):
    """Kura: thick white walls against fire, small and tall."""
    m = Plant(detail, seed)
    w, d = 2.9, 2.2
    m.block(vec(0, 0, 0.1), X * (w + 0.2), Y * (d + 0.2), Z * 0.35, "ishigaki", shade=(0.7, 0.9))
    walls(m, w, d, 0.4, 1.5, "dark")
    walls(m, w, d, 1.5, 4.2, "white")
    rise, out = 5.7, 0.7
    for s in (1, -1):
        m.panel(vec(s * (w + 0.5), s * (d + out), 3.95), vec(-s * (w + 0.5), s * (d + out), 3.95), vec(-s * (w + 0.5), 0, rise), vec(s * (w + 0.5), 0, rise), "tiles", uv=(0, 0, 0.6, 0.6))
        m.panel(vec(s * w, -s * d, 4.2), vec(s * w, s * d, 4.2), vec(s * w, 0.02 * s, rise - 0.15), vec(s * w, -0.02 * s, rise - 0.15), "white", shade=(0.65, 0.6))
        if m.detail < 3:
            m.panel(vec(-s * (w + 0.5), s * (d + out), 3.9), vec(s * (w + 0.5), s * (d + out), 3.9), vec(s * (w + 0.5), 0, rise - 0.08), vec(-s * (w + 0.5), 0, rise - 0.08), "white", shade=(0.45, 0.4), passes=SEEN)
    m.block(vec(0, 0, rise), X * (w + 0.55), Y * 0.16, Z * 0.14, "tiles", shade=(0.7, 0.95))
    if m.detail < 3:
        f = d + 0.02
        m.panel(vec(0.8, f, 0.45), vec(-0.8, f, 0.45), vec(-0.8, f, 2.5), vec(0.8, f, 2.5), "planks", shade=(0.6, 0.5))
        m.block(vec(0, d + 0.45, 2.75), X * 1.2, Y * 0.5, Z * 0.06, "tiles", shade=(0.6, 0.9), bottom=True)
        m.block(vec(0, d + 0.02, 3.35), X * 0.40, Y * 0.05, Z * 0.34, "dark")
    return m


def well(detail, seed):
    """A square of boards round the water, a roof, a rope and a bucket."""
    m = Plant(detail, seed)
    for k in range(8 if m.detail < 2 else 0):
        a = math.tau * k / 8
        m.block(vec(math.cos(a) * 1.35, math.sin(a) * 1.35, 0.02), X * 0.34, Y * 0.30, Z * 0.06, "stone", shade=(0.7, 0.9))
    for x, y, long, wide in ((0, 0.68, 0.80, 0.06), (0, -0.68, 0.80, 0.06), (0.68, 0, 0.06, 0.62), (-0.68, 0, 0.06, 0.62)):
        m.block(vec(x, y, 0.38), X * long, Y * wide, Z * 0.40, "planks", shade=(0.6, 0.95))
    m.panel(vec(-0.62, -0.62, 0.45), vec(0.62, -0.62, 0.45), vec(0.62, 0.62, 0.45), vec(-0.62, 0.62, 0.45), "dark", passes=SEEN)
    for x in (-0.78, 0.78):
        m.block(vec(x, 0, 1.25), X * 0.06, Y * 0.06, Z * 1.25, "beam", shade=(0.6, 0.9))
    for s in (1, -1):
        m.panel(vec(s * 1.15, s * 0.95, 2.15), vec(-s * 1.15, s * 0.95, 2.15), vec(-s * 1.15, 0, 2.75), vec(s * 1.15, 0, 2.75), "thatch", uv=(0, 0, 0.6, 0.6))
        if m.detail < 3:
            m.panel(vec(-s * 1.15, s * 0.95, 2.10), vec(s * 1.15, s * 0.95, 2.10), vec(s * 1.15, 0, 2.68), vec(-s * 1.15, 0, 2.68), "dark", passes=SEEN)
    if m.detail < 2:
        pole(m, vec(-0.8, 0, 2.0), vec(0.8, 0, 2.0), 0.05, "beam")
        pole(m, vec(0.15, 0, 1.98), vec(0.15, 0, 1.18), 0.018, "straw_rope", 4)
        m.core([(vec(0.15, 0, 0.92), 0.13, 0.13), (vec(0.15, 0, 1.18), 0.16, 0.16), (vec(0.15, 0, 1.12), 0.0, 0.0)], "planks", 8, 0, 0, 0.9, leaf=0)
    return m


def cart(detail, seed):
    """Daihachi-guruma: two wheels, a deck, long shafts, and rice in bales."""
    m = Plant(detail, seed)
    tilt = lambda y, z: vec(0, y, z - 0.10 * y)
    deck = 0.78
    for x in (-0.55, 0.0, 0.55) if m.detail < 3 else (0.0,):
        a, b = tilt(-1.35, deck), tilt(2.75 if x else 1.35, deck)
        wide = 0.05 if m.detail < 3 else 0.6
        m.block((a + b) / 2 + X * x, X * wide, vec(0, 0.02, 1) * 0.045, (b - a) / 2, "beam", shade=(0.7, 0.9), bottom=True)
    if m.detail < 3:
        for k in range(m.pick(7, 5, 2)):
            n = m.pick(7, 5, 2)
            m.block(tilt(-1.25 + 2.5 * k / (n - 1), deck + 0.06), X * 0.70, Y * m.pick(0.13, 0.2, 0.6), Z * 0.02, "planks", shade=(0.6, 1.0))
        m.block(tilt(2.7, deck), X * 0.62, Y * 0.04, Z * 0.04, "beam")
    n = m.pick(16, 10, 8, 6)
    for x in (-0.86, 0.86):
        c = vec(x, 0, 0.62)
        at = lambda a, r, side: c + vec(side, math.cos(a) * r, math.sin(a) * r)
        for k in range(n):
            a, b = math.tau * k / n, math.tau * (k + 1) / n
            m.panel(at(a, 0.62, -0.04), at(b, 0.62, -0.04), at(b, 0.62, 0.04), at(a, 0.62, 0.04), "beam", shade=(0.8, 0.8))
            for side in (-0.04, 0.04):
                q = [at(a, 0.62, side), at(b, 0.62, side), at(b, 0.50, side), at(a, 0.50, side)]
                m.panel(*(q if side < 0 else [q[1], q[0], q[3], q[2]]), "beam", shade=(0.9, 0.75), normal=X * side)
        if m.detail < 3:
            for k in range(m.pick(7, 5, 3)):
                a = math.tau * k / m.pick(7, 5, 3)
                pole(m, c, at(a, 0.54, 0), 0.026, "beam", 4)
            pole(m, c - X * 0.10, c + X * 0.10, 0.10, "beam", m.pick(8, 5, 4))
    # Bales: two below, one on top.
    for y, x, z in ((-0.55, 0, 0.30), (0.40, 0, 0.30), (-0.08, 0, 0.72))[: 3 if m.detail < 3 else 2]:
        c = tilt(y, deck + z)
        m.limb([c - X * 0.52, c - X * 0.45, c + X * 0.45, c + X * 0.52], [0.16, 0.24, 0.24, 0.16], "straw_rope", m.pick(9, 7, 5, 4), 0, (0, 0), (0.85, 0.85))
        if m.detail < 2:
            for x in (-0.28, 0, 0.28):
                m.limb([c + X * (x - 0.02), c + X * (x + 0.02)], [0.255, 0.255], "beam", m.pick(9, 7), 0, (0, 0), (0.9, 0.9))
    return m


def garden(detail, seed):
    """Five metres by four of earthed-up rows with radishes and greens."""
    m = Plant(detail, seed)
    r = np.random.default_rng(seed + 80)
    for row in range(5):
        y = -1.7 + 0.85 * row
        a, b = 0.30, 0.10
        for s in (1, -1):
            m.panel(vec(s * 2.5, y + s * a, -0.05), vec(-s * 2.5, y + s * a, -0.05), vec(-s * 2.4, y + s * b, 0.16), vec(s * 2.4, y + s * b, 0.16), "soil", shade=(0.6, 0.95))
        m.panel(vec(-2.4, y - b, 0.16), vec(2.4, y - b, 0.16), vec(2.4, y + b, 0.16), vec(-2.4, y + b, 0.16), "soil")
        if m.detail == 3:
            m.panel(vec(2.3, y, 0.1), vec(-2.3, y, 0.1), vec(-2.3, y, 0.42), vec(2.3, y, 0.42), "dense", leaf=1, passes=SEEN)
            continue
        n = m.pick(9, 7, 5)
        for k in range(n):
            root = vec(-2.2 + 4.4 * k / (n - 1) + r.uniform(-0.08, 0.08), y + r.uniform(-0.04, 0.04), 0.12)
            size, a = r.uniform(0.34, 0.50) * m.pick(1, 1.1, 1.3) * (0.75 if row % 2 else 1.0), r.uniform(0, math.pi)
            for turn in (0, math.pi / 2)[: m.pick(2, 2, 1)]:
                m.card(root, Z * size, vec(math.cos(a + turn), math.sin(a + turn), 0) * size * 0.62, "greens", root - Z * 0.3, 0.25, 0.95)
    return m


def command(detail, seed):
    """What stands within a general's curtains: his stool, those of his
    captains, a table with the map, a drum, spears in a rack, his umbrella."""
    m = Plant(detail, seed)
    def stool(x, y, turn=0.0):
        side, ahead = vec(math.cos(turn), math.sin(turn), 0), vec(-math.sin(turn), math.cos(turn), 0)
        c = vec(x, y, 0)
        if m.detail < 2:
            for s in (1, -1):
                pole(m, c + side * 0.22 * s - ahead * 0.18, c + side * 0.22 * s + ahead * 0.18 + Z * 0.46, 0.02, "beam", 4)
                pole(m, c + side * 0.22 * s + ahead * 0.18, c + side * 0.22 * s - ahead * 0.18 + Z * 0.46, 0.02, "beam", 4)
        m.block(c + Z * 0.47, side * 0.26, ahead * 0.20, Z * 0.025, "cloth", leaf=1.0, shade=(0.7, 0.95))
    for x, y, a in ((-3.0, 2.4, -0.5), (-3.0, 0.9, -1.3), (3.0, 2.4, 0.5), (3.0, 0.9, 1.3), (0, -2.6, 0)):
        stool(x, y, a)
    # The table: a shield laid on trestles.
    m.block(vec(0, -1.35, 0.62), X * 0.95, Y * 0.50, Z * 0.035, "planks", shade=(0.6, 1.0), bottom=True)
    if m.detail < 3:
        for x in (-0.7, 0.7):
            m.block(vec(x, -1.35, 0.3), X * 0.04, Y * 0.42, Z * 0.30, "beam")
        m.panel(vec(-0.6, -1.7, 0.665), vec(0.6, -1.7, 0.665), vec(0.6, -1.0, 0.665), vec(-0.6, -1.0, 0.665), "hide", passes=SEEN)
    # The war drum on its frame.
    c, n = vec(5.6, 1.6, 1.05), m.pick(14, 10, 7, 5)
    m.limb([c - Y * 0.42, c - Y * 0.2, c + Y * 0.2, c + Y * 0.42], [0.46, 0.56, 0.56, 0.46], "vermilion", n, 0, (0, 0), (0.9, 0.9))
    for s in (1, -1):
        m.disc(c + Y * 0.425 * s, X * 0.46 * s, Z * 0.46, "hide", n)
    if m.detail < 3:
        for x in (-0.68, 0.68):
            m.block(vec(5.6 + x, 1.6, 0.75), X * 0.05, Y * 0.07, Z * 0.80, "beam")
            m.block(vec(5.6 + x, 1.6, 0.05), X * 0.06, Y * 0.50, Z * 0.06, "beam")
        m.block(vec(5.6, 1.6, 0.42), X * 0.68, Y * 0.05, Z * 0.05, "beam")
    # Spears in a rack.
    for x in (-6.4, -4.6):
        m.block(vec(x, -1.4, 0.65), X * 0.05, Y * 0.05, Z * 0.70, "beam")
    m.block(vec(-5.5, -1.4, 1.25), X * 1.0, Y * 0.05, Z * 0.05, "beam")
    for k in range(m.pick(7, 6, 4, 2)):
        x = -6.2 + 1.4 * k / max(m.pick(7, 6, 4, 2) - 1, 1)
        foot, top = vec(x, -1.05, 0), vec(x + 0.03 * (k % 3), -1.62, 3.3)
        pole(m, foot, top, m.pick(0.022, 0.026, 0.04, 0.07), "vermilion", m.pick(5, 4, 3, 3))
        if m.detail < 2:
            pole(m, top, top + vec(0, -0.05, 0.34), 0.022, "white", 4)
    # The great umbrella that shows where he is.
    pole(m, vec(1.4, -3.4, 0), vec(1.4, -3.4, 4.3), 0.045, "dark", m.pick(6, 5, 4, 3))
    k = m.pick(14, 10, 8, 6)
    m.core([(vec(1.4, -3.4, 3.55), 1.25, 1.25), (vec(1.4, -3.4, 3.95), 1.22, 1.22), (vec(1.4, -3.4, 4.35), 0.05, 0.05)], "cloth", k, 0, 0.1, 0.95, leaf=1)
    m.core([(vec(1.4, -3.4, 4.35), 0.10, 0.10), (vec(1.4, -3.4, 4.6), 0.16, 0.16), (vec(1.4, -3.4, 4.8), 0.0, 0.0)], "gilt", m.pick(8, 6, 4), 0, 0, 1.0, leaf=0)
    return m


def nobori(detail, seed):
    """Tall banners in a row beside a camp."""
    m = Plant(detail, seed)
    for k in range(5):
        x = -4.4 + 2.2 * k
        pole(m, vec(x, 0, -0.2), vec(x, 0, 6.3), 0.05 * m.pick(1, 1, 1.3, 1.8), "culm", m.pick(6, 5, 4, 3))
        m.block(vec(x + 0.42, 0, 6.05), X * 0.46, Y * 0.02, Z * 0.02, "beam")
        rows = m.pick(6, 4, 2, 1)
        at = lambda u, v: vec(x + 0.05 + 0.8 * u, 0.13 * math.sin(3.2 * v + 2.0 * u + k) * u, 1.9 + 4.1 * v)
        for r in range(rows):
            v0, v1 = r / rows, (r + 1) / rows
            m.panel(at(0, v0), at(1, v0), at(1, v1), at(0, v1), "cloth", uv=(0, v0, 1, v1), leaf=1.0 if k % 2 == 0 else 0.0, sway=0.0, shade=(0.9, 0.95), normal=-Y + Z * 0.5)
        if m.detail < 3:
            for s in (1, -1):
                q = [vec(x + 0.1, 0, 4.9), vec(x + 0.8, 0, 4.9), vec(x + 0.8, 0, 5.6), vec(x + 0.1, 0, 5.6)]
                q = [p + Y * (0.13 * math.sin(3.2 * (p[2] - 1.9) / 4.1 + 2.0 * (p[0] - x) + k) * (p[0] - x) / 0.85 - 0.025 * s) for p in q]
                m.panel(*(q if s > 0 else [q[1], q[0], q[3], q[2]]), "stars" if seed == 1 else "coins", leaf=0.0 if k % 2 == 0 else 1.0, passes=SEEN, normal=-Y * s + Z * 0.5)
    return m


# What stands far off is modelled at a sixth of its size, and drawn six times
# larger: the level of detail goes by the distance divided by the scale.
FAR = 6.0


def shrink(m):
    m.points = [tuple(np.array(p) / FAR) for p in m.points]
    return m


def skirt(m, w, d, z, w1, d1, z1, at=vec(0, 0, 0), region="tiles", lip=0.35):
    """The roof between two storeys, its corners turned up."""
    n = m.pick(6, 4, 2, 1)
    curl = lambda t: 0.75 * abs(2 * t - 1) ** 3
    for a, b in (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1))):
        low = lambda t: at + vec(w * (a[0] + (b[0] - a[0]) * t), d * (a[1] + (b[1] - a[1]) * t), z + curl(t))
        top = lambda t: at + vec(w1 * (a[0] + (b[0] - a[0]) * t), d1 * (a[1] + (b[1] - a[1]) * t), z1)
        for k in range(n):
            t0, t1 = k / n, (k + 1) / n
            m.panel(low(t0), low(t1), top(t1), top(t0), region, uv=(t0, 0, t1, 0.8))
            if m.detail < 3:
                m.panel(low(t0) - Z * lip, low(t1) - Z * lip, low(t1), low(t0), "white", shade=(0.6, 0.75))
    if m.detail < 3:
        q = [at + vec(x * w * 0.98, y * d * 0.98, z - lip * 0.6) for x, y in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
        m.panel(*q, "dark", passes=SEEN)


def gable(m, c, front, w, h, deep):
    """A gable on a slope: `front` is where it looks."""
    side = np.cross(front, Z)
    apex = c + Z * h
    for s in (1, -1):
        q = [c + side * w * s, c + side * w * s - front * deep, apex - front * deep, apex]
        m.panel(*(q if s > 0 else q[::-1]), "tiles", uv=(0, 0, 0.4, 0.6), normal=side * s * h + Z * w)
    q = front * 0.12
    m.panel(c + side * w * 0.8 - q, c - side * w * 0.8 - q, apex - Z * h * 0.2 - q, apex - Z * h * 0.2 - q, "white", shade=(0.75, 0.6), normal=front)


def stone_base(m, w, d, z, w1, d1, z1, at=vec(0, 0, 0)):
    """Fitted stone that rises ever more steeply."""
    rows = m.pick(4, 3, 2, 1)
    size = lambda f: (w1 + (w - w1) * (1 - f) ** 1.8, d1 + (d - d1) * (1 - f) ** 1.8, z + (z1 - z) * f)
    for a, b in (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1))):
        for r in range(rows):
            (wa, da, za), (wb, db, zb) = size(r / rows), size((r + 1) / rows)
            p = lambda q, x, y, h: at + vec(q[0] * x, q[1] * y, h)
            m.panel(p(a, wa, da, za), p(b, wa, da, za), p(b, wb, db, zb), p(a, wb, db, zb), "ishigaki", uv=(0, r / rows, 1, (r + 1) / rows), shade=(0.8 + 0.1 * r / rows, 0.85 + 0.1 * r / rows))
    m.panel(*(at + vec(x * w1, y * d1, z1) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))), "soil")


def keep(m, floors, at, crown=True):
    """Storeys (half width, half depth, floor, height) under a gabled roof."""
    for k, (w, d, z, h) in enumerate(floors):
        walls(m, w, d, z, z + h, "castle", at)
        if k + 1 < len(floors):
            w1, d1, z1, _ = floors[k + 1]
            skirt(m, w + 1.7, d + 1.7, z + h - 0.3, w1, d1, z1 + 0.6, at)
        else:
            skirt(m, w + 1.7, d + 1.7, z + h - 0.3, w * 0.78, d * 0.5, z + h + 1.5, at)
            top = z + h + 1.5
            for s in (1, -1):
                m.panel(at + vec(s * w * 0.86, s * d * 0.55, top - 0.1), at + vec(-s * w * 0.86, s * d * 0.55, top - 0.1), at + vec(-s * w * 0.86, 0, top + 2.1), at + vec(s * w * 0.86, 0, top + 2.1), "tiles", uv=(0, 0, 0.8, 0.5))
                m.panel(at + vec(s * w * 0.78, -s * d * 0.5, top), at + vec(s * w * 0.78, s * d * 0.5, top), at + vec(s * w * 0.78, 0.05 * s, top + 2.0), at + vec(s * w * 0.78, -0.05 * s, top + 2.0), "white", shade=(0.8, 0.6))
            m.block(at + Z * (top + 2.15), X * w * 0.90, Y * 0.28, Z * 0.28, "tiles", shade=(0.7, 0.9))
            if crown:
                # The golden dolphins.
                for s in (1, -1):
                    m.block(at + vec(s * w * 0.84, 0, top + 3.0), X * 0.22, Y * 0.18, Z * 0.75, "gilt")
                    m.block(at + vec(s * w * 0.70, 0, top + 3.55), X * 0.35, Y * 0.14, Z * 0.16, "gilt")


def castle(detail, seed):
    """A keep of four storeys on its stone base, with a turret at the end of a
    white wall. It stands half a kilometre from most who see it."""
    m = Plant(detail, seed)
    stone_base(m, 17.5, 15, -7, 11.2, 9.6, 10)
    floors = [(10.4, 8.8, 10.0, 4.6), (8.6, 7.1, 16.2, 4.0), (6.6, 5.4, 21.6, 3.7), (4.7, 3.9, 26.7, 3.3)]
    keep(m, floors, vec(0, 0, 0))
    if m.detail < 2:
        for s in (1, -1):
            gable(m, vec(0, s * 10.0, 14.6), Y * s, 4.2, 3.4, 4.0)
            gable(m, vec(s * 9.9, 0, 20.1), X * s, 2.8, 2.5, 3.5)
            gable(m, vec(0, s * 6.6, 25.2), Y * s, 2.4, 2.0, 2.5)
    # The bailey: a lower wall on both sides, longer to the left.
    for x, half in ((-31, 21.0), (24, 14.0)):
        stone_base(m, half + 3.5, 8.0, -7, half, 5.2, 4.2, vec(x, 0, 0))
        for y in (4.7, -4.7):
            m.block(vec(x, y, 5.2), X * half, Y * 0.35, Z * 1.05, "white", shade=(0.75, 0.85))
            for s in (1, -1):
                m.panel(vec(x + s * half, y + s * 0.95, 6.1), vec(x - s * half, y + s * 0.95, 6.1), vec(x - s * half, y, 6.8), vec(x + s * half, y, 6.8), "tiles", uv=(0, 0, 1, 0.25))
    keep(m, [(5.0, 4.2, 4.2, 3.6), (3.7, 3.0, 9.2, 3.0)], vec(-46, 0, 0), crown=False)
    return shrink(m)


def temple(detail, seed):
    """A five-storeyed pagoda beside the great hall of a temple."""
    m = Plant(detail, seed)
    at = vec(17, 0, 0)
    stone_base(m, 7.5, 7.5, -4, 6.2, 6.2, 1.4, at)
    for k in range(5):
        w, z = 3.5 - 0.34 * k, 1.4 + 4.7 * k
        walls(m, w, w, z, z + 3.2, "vermilion", at)
        for s in (1, -1):
            for t in (-0.55, 0.0, 0.55) if m.detail < 2 else (0.0,) if m.detail == 2 else ():
                wide = w * 0.22
                m.panel(at + vec(s * wide + t * w, s * (w + 0.03), z + 0.3), at + vec(-s * wide + t * w, s * (w + 0.03), z + 0.3), at + vec(-s * wide + t * w, s * (w + 0.03), z + 2.5), at + vec(s * wide + t * w, s * (w + 0.03), z + 2.5), "white", shade=(0.7, 0.6))
                m.panel(at + vec(s * (w + 0.03), -s * wide + t * w, z + 0.3), at + vec(s * (w + 0.03), s * wide + t * w, z + 0.3), at + vec(s * (w + 0.03), s * wide + t * w, z + 2.5), at + vec(s * (w + 0.03), -s * wide + t * w, z + 2.5), "white", shade=(0.7, 0.6))
        reach = w + 2.9 - 0.12 * k
        last = k == 4
        skirt(m, reach, reach, z + 3.1, 0.25 if last else w - 0.34, 0.25 if last else w - 0.34, z + (6.2 if last else 4.9), at)
    m.core([(at + Z * 26.2, 0.45, 0.45), (at + Z * 27.0, 0.18, 0.18), (at + Z * 33.0, 0.05, 0.05)], "gilt", 6, 0, 0, 1.0, leaf=0)
    if m.detail < 2:
        for k in range(6):
            m.core([(at + Z * (28 + 0.7 * k), 0.62 - 0.06 * k, 0.62 - 0.06 * k), (at + Z * (28.18 + 0.7 * k), 0.62 - 0.06 * k, 0.62 - 0.06 * k)], "gilt", 7, 0, 0, 0.9, leaf=0)
    # The hall.
    hall = vec(-10, 0, 0)
    stone_base(m, 15.0, 11.5, -4, 13.8, 10.4, 1.3, hall)
    walls(m, 11.0, 7.6, 1.3, 6.4, "plaster", hall)
    if m.detail < 3:
        for x in np.linspace(-11.6, 11.6, m.pick(8, 6, 4)):
            for y in (8.8, -8.8):
                m.block(hall + vec(x, y, 3.9), X * 0.28, Y * 0.28, Z * 2.6, "vermilion")
    skirt(m, 14.4, 11.2, 6.4, 8.6, 4.6, 10.2, hall)
    for s in (1, -1):
        m.panel(hall + vec(s * 9.6, s * 5.0, 9.9), hall + vec(-s * 9.6, s * 5.0, 9.9), hall + vec(-s * 9.6, 0, 14.0), hall + vec(s * 9.6, 0, 14.0), "tiles", uv=(0, 0, 1, 0.7))
        m.panel(hall + vec(s * 8.6, -s * 4.6, 10.1), hall + vec(s * 8.6, s * 4.6, 10.1), hall + vec(s * 8.6, 0.05 * s, 13.8), hall + vec(s * 8.6, -0.05 * s, 13.8), "white", shade=(0.75, 0.6))
    m.block(hall + Z * 14.1, X * 9.9, Y * 0.35, Z * 0.35, "tiles", shade=(0.7, 0.9))
    return shrink(m)


# Continues PLANTS in nature.py.
BUILDINGS = {
    "farmhouse": (farmhouse, 2), "ruin": (ruin, 2), "shrine": (shrine, 1), "torii": (torii, 1), "fence": (fence, 2), "curtain": (curtain, 2),
    "lantern": (lantern, 1), "campfire": (campfire, 1), "stack": (stack, 1),
    "palisade": (palisade, 3), "bridge": (bridge, 2), "pier": (pier, 1),
    "wall": (earth_wall, 1), "storehouse": (storehouse, 1), "well": (well, 1), "cart": (cart, 1), "garden": (garden, 2),
    "command": (command, 1), "nobori": (nobori, 2), "castle": (castle, 1), "temple": (temple, 1),
}
