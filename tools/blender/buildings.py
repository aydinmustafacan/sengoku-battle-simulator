"""Farmhouses, shrines and what armies leave standing around, at four levels of
detail. They use the atlas and the vertex layout of the plants (nature.py).
Everything faces +y."""
import math

import numpy as np

from nature import SEEN, Plant, Z
from shapes import vec

X, Y = vec(1, 0, 0), vec(0, 1, 0)


def walls(m, w, d, low, high, region="plaster", at=vec(0, 0, 0)):
    """Four walls of half width w and half depth d."""
    p = lambda x, y, z: at + vec(x * w, y * d, z)
    for a, b in (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1))):
        long = 1.0 if a[1] == b[1] else 0.5
        m.panel(p(*a, low), p(*b, low), p(*b, high), p(*a, high), region, uv=(0, 0, long, 1), shade=(0.75, 0.62))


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
            m.panel(at + vec(s * w0, s * d0, z0), at + vec(-s * w0, s * d0, z0), at + vec(-s * w1, s * d1, z1), at + vec(s * w1, s * d1, z1), region, uv=(0, v[0], 1, v[1]))
            m.panel(at + vec(s * w0, -s * d0, z0), at + vec(s * w0, s * d0, z0), at + vec(s * w1, s * d1, z1), at + vec(s * w1, -s * d1, z1), region, uv=(0, v[0], 0.7, v[1]))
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


# Continues PLANTS in nature.py.
BUILDINGS = {
    "farmhouse": (farmhouse, 2), "shrine": (shrine, 1), "torii": (torii, 1), "fence": (fence, 2), "curtain": (curtain, 2),
    "lantern": (lantern, 1), "campfire": (campfire, 1), "stack": (stack, 1),
    "palisade": (palisade, 3), "bridge": (bridge, 2), "pier": (pier, 1),
}
