"""What shot tears out of a castle and what it leaves there: craters, that the
game lays on whatever was hit, and loose pieces that fly off and lie about.

A crater looks along +y, out of the wall, with z up it and its middle at the
origin. Loose pieces have theirs in their middle."""
import math

import numpy as np

from buildings import X, Y
from castle import Plant
from nature import SEEN, Z
from shapes import unit, vec


def patch(m, ring, y, region, dark, light, middle=None):
    """A ragged disc: corners `ring` in x and z, darker in the middle."""
    n = len(ring)
    c = vec(0, middle if middle is not None else y, 0)
    size = max(np.hypot(*p) for p in ring)
    at = lambda p: m.at(region, 0.5 + 0.48 * p[0] / size, 0.5 + 0.48 * p[1] / size)
    for k in range(n):
        p, q = ring[k], ring[(k + 1) % n]
        m.faces.append(tuple(m.vertex(*v, SEEN, 0, s, 0) for *v, s in (
            (c, Y, at((0, 0)), dark), (vec(q[0], y, q[1]), Y, at(q), light), (vec(p[0], y, p[1]), Y, at(p), light))))


def ragged(r, n, size, rough=0.28):
    out = []
    for k in range(n):
        a = math.tau * (k + r.uniform(-0.3, 0.3)) / n
        far = size * r.uniform(1 - rough, 1 + rough)
        out.append((math.cos(a) * far, math.sin(a) * far))
    return out


def lump(m, c, r, size, region="stone", shade=(0.5, 0.9), flat=0.8):
    """A broken stone: a box whose corners are all somewhere else."""
    a, b = r.uniform(0, math.tau), r.uniform(-0.6, 0.6)
    u = vec(math.cos(a) * math.cos(b), math.sin(a) * math.cos(b), math.sin(b))
    v = unit(np.cross(Z if abs(u[2]) < 0.8 else X, u))
    w = np.cross(u, v)
    half = size * vec(r.uniform(0.8, 1.15), r.uniform(0.6, 0.95), r.uniform(0.55, 0.85) * flat)
    p = {(i, j, k): c + (u * i * half[0] + v * j * half[1] + w * k * half[2]) * r.uniform(0.68, 1.06) for i in (-1, 1) for j in (-1, 1) for k in (-1, 1)}
    for q in (((-1, -1, -1), (1, -1, -1), (1, -1, 1), (-1, -1, 1)), ((1, 1, -1), (-1, 1, -1), (-1, 1, 1), (1, 1, 1)),
              ((1, -1, -1), (1, 1, -1), (1, 1, 1), (1, -1, 1)), ((-1, 1, -1), (-1, -1, -1), (-1, -1, 1), (-1, 1, 1)),
              ((-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)), ((-1, 1, -1), (1, 1, -1), (1, -1, -1), (-1, -1, -1))):
        light = lambda s: shade[0] + (shade[1] - shade[0]) * (0.5 + 0.5 * s[2])
        m.panel(*(p[s] for s in q), region, shade=(light(q[0]), light(q[2])))


def scar(detail, seed):
    """Seeds: three struck out of fitted stones, two through plastered walls, one
    through a roof."""
    m, r = Plant(detail, seed), np.random.default_rng(900 + seed)
    n = m.pick(15, 11, 8, 6)
    if seed <= 3:
        size = (0.72, 0.95, 0.80)[seed - 1]
        # Bruised stones around it, and the packing behind them.
        patch(m, ragged(r, n, size), 0.055, "rock", 0.16, 0.50, 0.03)
        patch(m, ragged(r, n, size * 0.66, 0.25), 0.062, "soil", 0.05, 0.25)
        patch(m, ragged(r, n, size * 0.26, 0.35), 0.068, "dark", 0.25, 0.60)
        for k in range(m.pick(16, 10, 5, 0)):
            a, far = r.uniform(0, math.tau), size * r.uniform(0.0, 0.72) ** 0.8
            lump(m, vec(math.cos(a) * far, 0.03, math.sin(a) * far), r, r.uniform(0.07, 0.15), shade=(0.16, 0.42))
        for k in range(m.pick(15, 10, 6, 0)):
            # Their broken edges.
            a = math.tau * (k + r.uniform(-0.3, 0.3)) / m.pick(15, 10, 6, 1)
            far = size * r.uniform(0.88, 1.12)
            lump(m, vec(math.cos(a) * far, 0.02, math.sin(a) * far), r, r.uniform(0.12, 0.24), shade=(0.42, 0.95), flat=0.6)
        if m.detail < 2:
            for k in range(7):
                # Cracks run off along the joints.
                a = math.tau * k / 7 + r.uniform(-0.3, 0.3)
                p, wide = vec(math.cos(a), 0, math.sin(a)) * size * 0.95, 0.030
                for step in range(3):
                    a += r.uniform(-0.7, 0.7)
                    q = p + vec(math.cos(a), 0, math.sin(a)) * r.uniform(0.18, 0.38)
                    side = unit(np.cross(Y, q - p)) * wide
                    up = Y * 0.05
                    m.panel(p - side + up, p + side + up, q + side * 0.6 + up, q - side * 0.6 + up, "dark", shade=(0.5, 0.6), passes=SEEN, normal=Y)
                    p, wide = q, wide * 0.6
        return m
    size = 0.62 if seed < 6 else 0.80
    if seed < 6:
        # Plaster off, clay and laths behind it, and a hole in the middle.
        patch(m, ragged(r, n, size * 1.25, 0.22), 0.020, "mud_wall", 0.45, 0.72)
        patch(m, ragged(r, n, size * 0.72, 0.30), 0.032, "dark", 0.25, 0.55)
        if m.detail < 2:
            for k in range(m.pick(7, 4)):
                x = size * (-0.8 + 1.6 * k / m.pick(6, 3))
                tall = math.sqrt(max(1 - (x / size) ** 2, 0.05)) * size
                a, b = sorted(r.uniform(-1, 1, 2) * tall)
                if b - a > 0.15:
                    m.block(vec(x, 0.03, (a + b) / 2), X * 0.016, Y * 0.014, Z * (b - a) / 2, "culm", shade=(0.4, 0.6))
            for k in range(m.pick(6, 3)):
                a = r.uniform(0, math.tau)
                c, t = vec(math.cos(a), 0, math.sin(a)) * size * 0.75 + Y * 0.06, r.uniform(-0.6, 0.6)
                along = unit(vec(math.sin(t) * 0.6, r.uniform(0.2, 0.9), math.cos(t)))
                side = unit(np.cross(along, X))
                m.block(c, np.cross(side, along) * 0.035, side * 0.012, along * r.uniform(0.12, 0.3), "beam", shade=(0.8, 1.0))
        return m
    patch(m, ragged(r, n, size, 0.25), 0.045, "dark", 0.25, 0.5)
    for k in range(m.pick(4, 3, 2, 0)):
        x = size * (-0.6 + 0.4 * k)
        m.block(vec(x, 0.02, 0), X * 0.045, Y * 0.05, Z * size * r.uniform(0.55, 0.85), "beam", shade=(0.45, 0.6))
    for k in range(m.pick(14, 8, 4, 0)):
        a, t = r.uniform(0, math.tau), r.uniform(-0.5, 0.5)
        c = vec(math.cos(a) * size, 0.06, math.sin(a) * size) * vec(r.uniform(0.9, 1.2), 1, r.uniform(0.9, 1.2))
        u = vec(math.cos(t), r.uniform(-0.3, 0.3), math.sin(t))
        m.block(c, u * 0.13, Y * 0.025, unit(np.cross(u, Y)) * 0.15, "tiles", shade=(0.6, 0.95))
    return m


def shard(detail, seed):
    """Seeds: two stones, tiles, a broken beam, a slab of plaster, boards."""
    m, r = Plant(detail, seed), np.random.default_rng(950 + seed)
    o = vec(0, 0, 0)
    if seed <= 2:
        lump(m, o, r, (0.34, 0.24)[seed - 1], shade=(0.55, 0.95))
        if seed == 1 and m.detail < 2:
            lump(m, vec(0.16, 0.08, 0.02), r, 0.22, shade=(0.55, 0.95))
    elif seed == 3:
        for k in range(m.pick(3, 2, 1)):
            t = r.uniform(-0.5, 0.5)
            u = vec(math.cos(t), math.sin(t), r.uniform(-0.2, 0.2))
            m.block(vec(0.10 * k - 0.1, 0.05 * k, 0.045 * k), u * 0.15, unit(np.cross(Z, u)) * 0.13, Z * 0.022, "tiles", shade=(0.6, 0.9), bottom=True)
    elif seed == 4:
        m.block(o, X * 0.85, Y * 0.09, Z * 0.10, "beam", shade=(0.6, 0.85), bottom=True)
        if m.detail < 2:
            for k in range(5):
                # Torn, not sawn.
                m.block(vec(0.85 + 0.04 * k, r.uniform(-0.06, 0.06), r.uniform(-0.07, 0.07)), X * r.uniform(0.08, 0.22), Y * 0.016, Z * 0.018, "beam", shade=(0.85, 1.0), bottom=True)
    elif seed == 5:
        m.block(o, X * 0.34, Y * 0.26, Z * 0.035, "white", shade=(0.65, 0.85), bottom=True)
        m.block(vec(0.05, 0.03, -0.05), X * 0.27, Y * 0.20, Z * 0.03, "mud_wall", shade=(0.5, 0.7), bottom=True)
    else:
        for k in range(m.pick(2, 2, 1)):
            m.block(vec(0.05, 0.16 * k, 0.03 * k), X * 0.55 + Y * 0.08 * k, Y * 0.085, Z * 0.018, "planks", shade=(0.6, 0.9), bottom=True)
    return m


DEBRIS = {"scar": (scar, 6), "shard": (shard, 6)}
