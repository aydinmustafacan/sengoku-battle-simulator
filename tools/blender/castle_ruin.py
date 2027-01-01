"""The last looks of a building: its bare frame after a fire, still standing, and
the wreck that it makes when it was shot to pieces instead. For the houses in
castle_yard.py and the towers, gates and keeps in castle.py."""
import math

import numpy as np

from buildings import X, Y
from castle_roof import SIDES
from nature import Z
from shapes import unit, vec

CHAR, WOOD = (0.20, 0.42), (0.55, 0.85)


def beam(m, p, q, thick, shade=CHAR, deep=1.0):
    """A squared timber from p to q."""
    along = q - p
    if np.linalg.norm(along) < 0.05:
        return
    a = unit(along)
    side = np.cross(a, Z)
    side = unit(side) if np.linalg.norm(side) > 0.05 else X
    m.block((p + q) / 2, side * thick, unit(np.cross(side, a)) * thick * deep, along / 2, "beam", shade=shade, bottom=True)


def both(m, a, b, c, d, region, shade, back=None, passes=None):
    """A thin sheet, seen from either side."""
    more = {} if passes is None else {"passes": passes}
    m.panel(a, b, c, d, region, shade=shade, **more)
    m.panel(b, a, d, c, back or region, shade=(shade[0] * 0.7, shade[1] * 0.7), **more)


def frame(m, w, d, low, eave, ridge=None, seed=0, clad=0.3, region="planks", thick=0.13, over=0.9, hip=0.0, at=vec(0, 0, 0)):
    """Posts, plates and rafters, black, with shreds of wall and roof in them.
    `ridge`: its height, along x; None for a storey that carries another. `hip`:
    how much shorter than the walls the ridge is on each side."""
    r = np.random.default_rng(900 + seed)
    nx = max(m.pick(2, 2, 2, 1), round(2 * w / m.pick(1.35, 1.7, 2.6, 6.0)))
    ny = max(1, round(2 * d / m.pick(1.35, 1.7, 2.6, 6.0)))
    xs, ys = np.linspace(-w, w, nx + 1), np.linspace(-d, d, ny + 1)
    fat = thick * m.pick(1, 1, 1.25, 1.7)
    dark = lambda: tuple(s * r.uniform(0.75, 1.35) for s in CHAR)
    ring = []
    for a, b in SIDES:
        along = xs if a[1] == b[1] else ys
        spots = [vec(x, a[1] * d, 0) if a[1] == b[1] else vec(a[0] * w, x, 0) for x in along]
        ring.append(spots if np.dot(spots[1] - spots[0], vec(b[0] - a[0], b[1] - a[1], 0)) > 0 else spots[::-1])
    for spots in ring:
        tops = []
        for k, p in enumerate(spots[:-1]):
            # The corners hold; of the others some have burnt through.
            tall = eave - low if k == 0 or r.uniform() > 0.18 else (eave - low) * r.uniform(0.25, 0.7)
            tops.append(tall)
            lean = vec(r.uniform(-0.02, 0.02), r.uniform(-0.02, 0.02), 1) * tall / 2
            m.block(at + p + Z * low + lean, X * fat, Y * fat, lean, "beam", shade=dark())
        tops.append(eave - low)
        for k in range(len(spots) - 1):
            p, q = at + spots[k], at + spots[k + 1]
            if tops[k] > (eave - low) * 0.9 or r.uniform() < 0.5:
                sag = Z * (0 if tops[k + 1] > (eave - low) * 0.9 else -r.uniform(0.1, 0.5))
                beam(m, p + Z * eave, q + Z * eave + sag, fat, dark(), 1.15)
            if m.detail < 3 and r.uniform() < 0.6:
                h = low + (eave - low) * 0.45
                beam(m, p + Z * h, q + Z * h, fat * 0.6, dark())
            if r.uniform() < clad and m.detail < 3:
                # What the fire left of the wall, its top eaten away.
                h = [(eave - low) * r.uniform(0.25, 0.95) for _ in range(2)]
                shade = (r.uniform(0.30, 0.45), 0.10)
                both(m, p + Z * low, q + Z * low, q + Z * (low + h[1]), p + Z * (low + h[0]), region, shade, "mud_wall" if region != "planks" else None)
    if ridge is None:
        return
    # King posts, the ridge, and what is left of the rafters.
    end = w - hip
    for x in np.linspace(-end, end, m.pick(4, 4, 3, 2)):
        beam(m, at + vec(x, 0, eave), at + vec(x, 0, ridge), fat, dark())
        beam(m, at + vec(x, -d, eave), at + vec(x, d, eave), fat, dark(), 1.3)
    gap = r.uniform(-0.5, 0.5) * end
    beam(m, at + vec(-end - 0.3, 0, ridge), at + vec(gap, 0, ridge - 0.05), fat, dark())
    beam(m, at + vec(gap + 0.5, 0, ridge - 0.2), at + vec(end + 0.3, 0, ridge), fat, dark())
    n = m.pick(15, 11, 6, 2) if w > 4 else m.pick(9, 7, 4, 2)
    out = over / d
    drop = (ridge - eave) * out
    for s in (1, -1):
        last = None
        for x in np.linspace(-w - 0.3, w + 0.3, n + 1):
            top = vec(min(max(x, -end), end), 0, ridge + 0.05)
            foot = vec(x, s * (d + over), eave - drop)
            whole = r.uniform()
            f, g = 0.0, 1.0
            if whole < 0.22:
                g = r.uniform(0.35, 0.7)
            elif whole < 0.38:
                f = r.uniform(0.3, 0.6)
            elif whole < 0.48:
                last = None
                continue
            p, q = at + foot + (top - foot) * f, at + foot + (top - foot) * g
            beam(m, p, q, fat * 0.55, dark())
            if last is not None and m.detail < 3 and r.uniform() < 0.30:
                # A few rows of tiles still hang on them.
                u = r.uniform(0.0, 0.45)
                v = u + r.uniform(0.2, 0.4)
                a, b = (at + e[0] + (e[1] - e[0]) * u + Z * 0.1 for e in (last, (foot, top)))
                c, e = (at + e[0] + (e[1] - e[0]) * v + Z * 0.1 for e in ((foot, top), last))
                if s > 0:
                    a, b, c, e = b, a, e, c
                both(m, a, b, c, e, "tiles", (0.22, 0.32), "planks")
            last = (foot, top)
        if m.detail < 3:
            for v in (0.3, 0.68):
                a, b = (at + vec(x * (1 - v) + min(max(x, -end), end) * v, s * (d + over) * (1 - v), eave - drop + (ridge - eave + drop) * v - 0.08) for x in sorted(r.uniform(-w, w, 2)))
                beam(m, a, b, fat * 0.5, dark())


def embers(m, w, d, z, seed=0, much=1.0):
    """The burnt roof on the floor below: ash, and beams across each other."""
    r = np.random.default_rng(950 + seed)
    i, j = m.pick(8, 6, 4, 2), m.pick(5, 4, 3, 2)
    hump = lambda x, y: z + 0.06 + 0.7 * much * max(0, 1 - (x / w) ** 2) * max(0, 1 - (y / d) ** 2) * (0.75 + 0.3 * math.sin(2.1 * x + 1.7 * y + seed))
    for a in range(i):
        for b in range(j):
            at = lambda u, v: vec(w * 0.96 * (2 * u / i - 1), d * 0.96 * (2 * v / j - 1), hump(w * 0.96 * (2 * u / i - 1), d * 0.96 * (2 * v / j - 1)))
            s = r.uniform(0.14, 0.30)
            m.panel(at(a, b), at(a + 1, b), at(a + 1, b + 1), at(a, b + 1), "soil" if r.uniform() < 0.4 else "dark", shade=(s, s), normal=Z)
    for _ in range(int(m.pick(12, 8, 4, 1) * much)):
        x, y, t, long = r.uniform(-w, w) * 0.7, r.uniform(-d, d) * 0.6, r.uniform(0, math.pi), r.uniform(0.6, 1.6)
        p = vec(x, y, hump(x, y) + 0.15)
        way = vec(math.cos(t), math.sin(t), r.uniform(-0.1, 0.5)) * long
        beam(m, p - way * 0.5, p + way, 0.09, CHAR)


def slab(m, c, u, v, out, seed, tiles="tiles", under="planks", shade=(0.8, 1.0), ragged=0.3):
    """A piece of roof or wall that came down whole: half sides u and v, seen from
    `out`, its edges broken away."""
    r = np.random.default_rng(970 + seed)
    i = max(2, round(2 * np.linalg.norm(u) / m.pick(0.75, 1.1, 1.8, 4.0)))
    j = max(2, round(2 * np.linalg.norm(v) / m.pick(0.75, 1.1, 1.8, 4.0)))
    if np.dot(np.cross(u, v), out) < 0:
        u = -u
    jolt = {}
    for a in range(i + 1):
        for b in range(j + 1):
            edge = a in (0, i) or b in (0, j)
            shake = r.uniform(-0.16, 0.16, 2) if edge else (0, 0)
            bent = 0.10 * math.sin(2.0 * a + seed) * math.sin(1.4 * b)
            jolt[a, b] = c + u * (2 * a / i - 1 + shake[0]) + v * (2 * b / j - 1 + shake[1]) + out * bent
    for a in range(i):
        for b in range(j):
            if m.detail < 3 and (a in (0, i - 1) or b in (0, j - 1)) and r.uniform() < ragged:
                continue
            p = [jolt[a, b], jolt[a + 1, b], jolt[a + 1, b + 1], jolt[a, b + 1]]
            dim = r.uniform(0.85, 1.1)
            m.panel(*p, tiles, shade=(shade[0] * dim, shade[1] * dim))
            q = [x - out * 0.14 for x in p]
            m.panel(q[1], q[0], q[3], q[2], under, shade=(0.35, 0.45))
    if m.detail < 3:
        # Rafters stick out of its edge.
        for k in range(m.pick(7, 5, 3)):
            f = r.uniform(-0.9, 0.9)
            p = c + u * f - out * 0.22
            beam(m, p - v * r.uniform(0.6, 1.0), p + v * r.uniform(0.95, 1.3), 0.06, WOOD)


def wreck(m, w, d, high, seed, wall="white", z=0.0, big=1.0):
    """What guns leave: two halves of a roof on top of broken walls. Nothing here
    has burnt. `z`: the floor it lies on; `high`: how high it heaps up."""
    r = np.random.default_rng(980 + seed)
    i, j = m.pick(10, 7, 4, 3), m.pick(6, 5, 3, 2)
    full = 0.55 if big < 2 else 0.8
    hump = lambda x, y: z + 0.04 + high * full * max(0, 1 - (x / (1.12 * w)) ** 2) * max(0, 1 - (y / (1.2 * d)) ** 2) * (0.8 + 0.25 * math.sin(1.3 * x + 2.1 * y + seed))
    for a in range(i):
        for b in range(j):
            at = lambda u, v: vec(w * 1.1 * (2 * u / i - 1), d * 1.18 * (2 * v / j - 1), hump(w * 1.1 * (2 * u / i - 1), d * 1.18 * (2 * v / j - 1)))
            s = r.uniform(0.45, 0.8)
            m.panel(at(a, b), at(a + 1, b), at(a + 1, b + 1), at(a, b + 1), "mud_wall" if r.uniform() < 0.2 else "soil", shade=(s, s * r.uniform(0.8, 1.2)))
    # Stumps of wall, highest at the corners.
    for a, b in SIDES:
        p, q = vec(a[0] * w, a[1] * d, z), vec(b[0] * w, b[1] * d, z)
        n = max(2, round(np.linalg.norm(q - p) / m.pick(0.8, 1.2, 2.2, 4.5)))
        rise = [high * (0.12 + 0.62 * abs(2 * k / n - 1) ** 2.2) * r.uniform(0.5, 1.15) for k in range(n + 1)]
        for k in range(n):
            e, f = p + (q - p) * k / n, p + (q - p) * (k + 1) / n
            both(m, e, f, f + Z * rise[k + 1], e + Z * rise[k], wall, (0.55, 0.8), "mud_wall")
    # The roof broke along its ridge, and a long one across it too.
    n = 1 if w < 1.6 * d and big <= 1 else 2
    for k in range(2 * n):
        s, b = 1 if k % 2 else -1, (k // 2 + 0.5) * 2 / n - 1
        tilt = r.uniform(0.15, 0.50)
        turn = r.uniform(-0.3, 0.3)
        u = vec(math.cos(turn), math.sin(turn), r.uniform(-0.28, 0.28) if n > 1 else r.uniform(-0.1, 0.1)) * w / n * r.uniform(0.66, 0.9)
        v = vec(-math.sin(turn) * 0.4, s * math.cos(tilt), -math.sin(tilt)) * d * r.uniform(0.5, 0.74)
        out = unit(np.cross(u, v))
        out = out if out[2] > 0 else -out
        c = vec(w * (b * 0.95 + r.uniform(-0.12, 0.12)), s * d * r.uniform(0.45, 0.68), z + high * (r.uniform(0.55, 0.85) if big < 2 else r.uniform(0.38, 0.6)))
        slab(m, c, u, v, out, seed * 7 + k)
    if m.detail < 3:
        # Walls that fell outwards, in one piece.
        for k in range(m.pick(5, 4, 2)):
            a = math.tau * (k + 0.5 * r.uniform()) / m.pick(5, 4, 2)
            way = unit(vec(math.cos(a) * d, math.sin(a) * w, 0))
            c = vec(math.cos(a) * (w + 0.35), math.sin(a) * (d + 0.35), z + 0.28)
            lie = r.uniform(0.25, 0.55)
            u, v = np.cross(way, Z) * r.uniform(0.6, 1.1) * big, vec(way[0] * math.cos(lie), way[1] * math.cos(lie), -math.sin(lie)) * r.uniform(0.4, 0.7) * big
            slab(m, c, u, v, unit(np.cross(u, v)) * (1 if np.cross(u, v)[2] > 0 else -1), seed * 11 + k, wall, "mud_wall", (0.7, 0.85), 0.45)
    for _ in range(int(m.pick(20, 13, 6, 3) * big)):
        x, y, t, long = r.uniform(-w, w) * 0.95, r.uniform(-d, d) * 1.0, r.normal(math.pi / 2, 0.8), r.uniform(0.7, 2.0) * big ** 0.5
        way = vec(math.cos(t), math.sin(t), r.uniform(-0.15, 0.75)) * long
        p = vec(x, y, hump(x, y) + 0.15)
        beam(m, p - way * 0.5, p + way * 0.9, 0.09 * big ** 0.5, tuple(s * r.uniform(0.7, 1.15) for s in WOOD))
    for _ in range(int(m.pick(60, 28, 9, 0) * big)):
        a, far = r.uniform(0, math.tau), r.uniform(0.3, 1.28)
        x, y, t = math.cos(a) * w * far, math.sin(a) * (d * far + 0.4), r.uniform(0, math.pi)
        u = unit(vec(math.cos(t), math.sin(t), r.uniform(-0.5, 0.5)))
        v = unit(np.cross(Z, u))
        m.block(vec(x, y, hump(x, y) + 0.05), u * 0.17, v * 0.15, np.cross(u, v) * 0.03, "tiles" if r.uniform() < 0.7 else wall, shade=(0.6, 1.0))
