"""The parts castles are built from, and what armies bring to take them, at four
levels of detail. They have the vertex layout of the plants. What there is much of comes from
the repeating textures of castle_paint.py, the rest from the plants' atlas.

Parts stand on the game's grid of `CELL` metres. Outside is +y, z = 0 is the
ground on top of the wall. Faces follow the ground the simulation climbs on:
a wall of height h drops by h across one cell (see `sim_core::world::castle`).
"""
import math

import numpy as np

import nature
from buildings import X, Y, pole, stone_base, walls
from castle_paint import LAYERS, METRES
from castle_roof import balcony, gable, hip_and_gable, quad, quoins, skirt, trim, wavy
from castle_ruin import beam, embers, frame, wreck
from castle_wear import gone, hollow, keep_holes, tear
from nature import SEEN, SEEN_AND_SHADOW, Z
from shapes import unit, vec

CELL = 4.0
# Heights walls come in, by shape.
HEIGHTS = (4.0, 8.0, 12.0)
# Cells a gate is wide, and metres its ramp runs out for every metre it rises.
GATE_CELLS = 2
RAMP_RUN = 2.0
# How far the stones stand out of the ground they cover.
PROUD = 0.10


# What the regions of the atlas become here.
REPEATS = {"ishigaki": "ishigaki", "tiles": "tiles", "castle": "storey", "white": "plaster", "planks": "planks", "stone": "stone"}


class Plant(nature.Plant):
    """Its panels carry metres instead of a place in the atlas, wherever there is
    a repeating texture. Of the fitted stones only the metres up from the `foot`
    count: castle.wesl takes the way along a wall from where it stands, so that
    no two cells look alike. `rise`: metres of wall per metre of height."""

    foot, rise = 0.0, 1.0
    # What shot and fire took, see castle_wear.py; `whole` while it doesn't count.
    holes, charred, whole = (), False, False
    # How much larger than usual the bits are that a hole leaves out.
    coarse = 1.0
    # Whether its edge follows the hole, rather than whole tiles and boards.
    round = False

    def panel(self, a, b, c, d, region, uv=(0, 0, 1, 1), leaf=0.0, sway=0.0, shade=(1.0, 1.0), passes=SEEN_AND_SHADOW, normal=None):
        if region not in REPEATS:
            if gone(self, (a + b + c + d) / 4):
                return
            return super().panel(a, b, c, d, region, uv, leaf, sway, shade, passes, normal)
        name = REPEATS[region]
        n = np.cross(b - a, d - a)
        n = unit(normal if normal is not None else n if np.linalg.norm(n) > 1e-9 else np.cross(c - b, d - b))
        # Along the ground: x or y, whichever the face runs along more.
        along = X if abs(n[1]) >= abs(n[0]) else Y
        tall = np.linalg.norm((c + d - a - b) / 2)
        if name == "storey":
            # Which wall it is: at night other windows are lit in each.
            sway = (0.618 * a[2] + 0.27 * n[0] + 0.41 * n[1] + 0.13 * a[0]) % 1.0
            windows = max(1, round(np.linalg.norm(b - a) / (METRES[name] / 4)))
            # Clear of the edges, where the next repeat shines through.
            uvs = [(windows / 4 * u, v) for u, v in ((0, 0.99), (1, 0.99), (1, 0.01), (0, 0.01))]
        elif name == "ishigaki":
            uvs = [(np.dot(p, along), -(p[2] - self.foot) * self.rise) for p in (a, b, c, d)]
        elif name == "plaster":
            uvs = [(np.dot(p, along), v) for p, v in ((a, tall), (b, tall), (c, 0), (d, 0))]
        elif abs(n[2]) > 0.98:
            uvs = [(p[0], p[1]) for p in (a, b, c, d)]
        else:
            uvs = [(np.dot(p, along), v) for p, v in ((a, 0), (b, 0), (c, -tall), (d, -tall))]
        if name != "storey":
            uvs = [(u / METRES[name], v / METRES[name]) for u, v in uvs]
        left = tear(self, (a, b, c, d), uvs, (shade[0], shade[0], shade[1], shade[1]), [n] * 4, lath=name in ("storey", "plaster"))
        for kind, p, at, dark, _ in [("face", (a, b, c, d), uvs, (shade[0], shade[0], shade[1], shade[1]), None)] if left is None else left:
            if kind == "lath":
                # The plaster is off, and shows what it was put on.
                super().panel(*(q - n * 0.05 for q in p), "mud_wall", (0, 0, 1, 1), 0, 0, (dark[0] * 0.62, dark[2] * 0.62), passes, n)
            else:
                self.sheet(p, n, at, passes, name, sway, dark, leaf)

    def sheet(self, points, n, uvs, passes, name, sway, shade, leaf):
        face = []
        for p, at, dark in zip(points, uvs, shade):
            face.append(self.vertex(p, n, (0, 0), passes + 4 * (LAYERS.index(name) + 1), sway, dark, leaf))
            self.uvs[-1] = (at[0], 1 - at[1])
        self.faces.append(tuple(face))

    def block(self, c, x, y, z, *args, **more):
        if max(np.linalg.norm(a) for a in (x, y, z)) < 0.7 and gone(self, c):
            return
        # Its axes may be given in any order, but not leave it inside out.
        super().block(c, x if np.dot(np.cross(x, y), z) > 0 else -np.asarray(x), y, z, *args, **more)


def face(m, at, us, vs, region="ishigaki", shade=(0.78, 1.0), light=1.0):
    """A sheet of stones over `at(u, v)` with u, v in 0..1; `v` rises."""
    e = 1e-3
    for i in range(us):
        for j in range(vs):
            u0, u1, v0, v1 = i / us, (i + 1) / us, j / vs, (j + 1) / vs
            p = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]
            c = ((u0 + u1) / 2, (v0 + v1) / 2)
            n = np.cross(at(c[0] + e, c[1]) - at(*c), at(c[0], c[1] + e) - at(*c))
            if np.linalg.norm(n) < 1e-12:
                continue
            s = lambda v: (shade[0] + (shade[1] - shade[0]) * v) * light
            m.panel(*p, region, shade=(s(v0), s(v1)), normal=n / np.linalg.norm(n))


def stones(m, n, spread, size, z=lambda x, y: 0.0, seed=0, region="rock"):
    """Loose stones over the rectangle `spread`."""
    rng = np.random.default_rng(700 + seed)
    for _ in range(n):
        x, y = rng.uniform(spread[0], spread[1]), rng.uniform(spread[2], spread[3])
        r = rng.uniform(0.5, 1.0) * size
        a = rng.uniform(0, math.pi)
        s, t = vec(math.cos(a), math.sin(a), rng.uniform(-0.3, 0.3)), vec(-math.sin(a), math.cos(a), rng.uniform(-0.3, 0.3))
        m.block(vec(x, y, z(x, y) + r * 0.25), s * r, t * r * rng.uniform(0.6, 0.9), Z * r * 0.55, "stone" if region == "rock" else region, shade=(0.55, 0.9))


def wall_plant(detail, seed):
    """For what stands on a slope of `h` metres a cell, and that height."""
    m, h = Plant(detail, seed), HEIGHTS[(seed - 1) % 3]
    m.foot, m.rise = -h, math.hypot(h, CELL) / h
    return m, h


def stone_wall(detail, seed):
    """One cell of a wall's face, for each height; then twice with stones shot out
    of it, and twice about to come down."""
    m, h = wall_plant(detail, seed)
    worn = (seed - 1) // 3
    rows = max(1, round(math.hypot(h, CELL) / m.pick(4.0, 4.0, 4.0, 7.0)))
    bulge = lambda u, v: PROUD * (1 + 0.6 * math.sin(math.pi * v))
    n = np.array((0.0, h, CELL)) / math.hypot(h, CELL)
    plane = lambda u, v, out: vec(2.0 - CELL * u, 2.0 - CELL * v, -h + h * v) + n * out
    if not worn:
        # Seen from outside, left is +x.
        face(m, lambda u, v: plane(u, v, bulge(u, v)), 1, rows)
    else:
        badly, other = worn > 2, worn % 2 == 0
        long = math.hypot(h, CELL)
        # Where shot struck: how far along, how far up, and its size in metres.
        spots = [(0.42, 0.56, 1.35), (0.68, 0.40, 1.0)] if badly else [(0.40, 0.60, 0.72)]
        if h > 5:
            spots += [(0.60, 0.80, 0.85), (0.36, 0.24, 0.9)] if badly else [(0.66, 0.34, 0.6)]
        if other:
            spots = [(1 - u, 0.94 - v, r * 0.95) for u, v, r in spots]
        # The fill presses the stones out before they go.
        push = 0.36 if badly else 0.12
        swell = lambda u, v: bulge(u, v) + push * math.sin(math.pi * u) ** 2 * math.sin(math.pi * v)
        m.holes, m.coarse, m.round = [(plane(u, v, swell(u, v)), r) for u, v, r in spots], 0.6, True
        # The edges stay, for the cells beside it.
        ground = lambda u, v: plane(u, v, 0.05)
        for k, (u, v, r) in enumerate(spots):
            du, dv = min(r * 1.35 / CELL, u - 0.02, 0.98 - u), min(r * 1.35 / long, v - 0.02, 0.98 - v)
            high = 0.05 + 0.012 * k + (0.35 if m.detail > 2 and badly else 0.10 if m.detail > 2 else 0)
            p = [plane(u + x * du, v + y * dv, high) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            m.whole = True
            # Behind the faced stones lies a packing of small ones and earth.
            m.panel(*p, "rock", shade=(0.26, 0.44))
            m.whole = False
        face(m, lambda u, v: plane(u, v, swell(u, v)), m.pick(6, 4, 2, 1), m.pick(2, 2, 1, 1) * max(rows, 2))
        m.whole = True
        r = np.random.default_rng(seed + 80)
        if m.detail < 2:
            # Some hang loose at the edge of the hole.
            for u, v, size in spots:
                for _ in range(m.pick(26, 10)):
                    a, far = r.uniform(0, 2 * math.pi), size * r.uniform(0, 1) ** 0.5 * 0.95
                    x, y = u + math.cos(a) * far / CELL, v + math.sin(a) * far / long
                    if 0.05 < x < 0.95 and 0.04 < y < 0.96:
                        g, a = r.uniform(0.07, 0.17), r.uniform(-1.5, 1.5)
                        up = np.cross(n, X)
                        m.block(ground(x, y) + n * g * 0.3, (X * math.cos(a) + up * math.sin(a)) * g * 1.2, (up * math.cos(a) - X * math.sin(a)) * g, n * g * 0.8, "stone", shade=(0.24, 0.52))
                for _ in range(m.pick(11, 5)):
                    a, far = r.uniform(0, 2 * math.pi), size * r.uniform(0.5, 1.0)
                    x, y = u + math.cos(a) * far / CELL, v + math.sin(a) * far / long
                    if 0.08 < x < 0.92:
                        g, a = r.uniform(0.09, 0.22), r.uniform(-0.5, 0.5)
                        up = np.cross(n, X)
                        m.block(ground(x, y) + n * g * 0.4, (X * math.cos(a) + up * math.sin(a)) * g * 1.3, (up * math.cos(a) - X * math.sin(a)) * g, n * g * 0.8, "stone", shade=(0.25, 0.7))
        # What fell lies at the foot.
        stones(m, m.pick(22, 12, 6, 2) if badly else m.pick(7, 4, 2, 0), (-1.9, 1.9, 2.0, 3.6 if badly else 2.9), 0.42 if badly else 0.30, lambda x, y: -h, seed)
        m.whole = False
    m.block(vec(0, -1.92, 0.02), X * 2.0, Y * 0.26, Z * 0.12, "stone", shade=(0.7, 0.9))
    return m


def stone_corner(detail, seed):
    """Where two faces meet, at the angle of either: the ground beneath may be
    folded along the edge or across it, and must not come through."""
    m, h = wall_plant(detail, seed)
    k = m.pick(6, 4, 3, 2)
    lift = lambda u, v: vec(1, 1, 0.6) / 1.54 * PROUD * 1.3
    # The outer corner is at +x +y; two halves meet on the diagonal.
    surf = lambda u, v: vec(2.0 - CELL * u, 2.0 - CELL * v, -h + h * min(u, v)) + lift(u, v)
    for i in range(k):
        for j in range(k):
            u0, u1, v0, v1 = i / k, (i + 1) / k, j / k, (j + 1) / k
            p = [surf(u0, v0), surf(u1, v0), surf(u1, v1), surf(u0, v1)]
            n = np.cross(p[1] - p[0], p[3] - p[0])
            low, high = 0.75 + 0.2 * u0 * v0, 0.75 + 0.25 * u1 * v1
            m.panel(*p, "ishigaki", shade=(low, high), normal=n / max(np.linalg.norm(n), 1e-9))
    quoins(m, lambda f: vec(2.0 - CELL * f, 2.0 - CELL * f, -h + h * f) + lift(0, 0), 1, 1, round(h / 0.62), seed, 0.09, (1.35, 0.70))
    return m


def rubble(detail, seed):
    """A breach: what lay in the wall slid down in front of it, and fans out at
    the foot. For each height: twice in the middle of a breach, then where the
    wall still stands at +x and at -x, with what is left of its face."""
    m, h = Plant(detail, seed), HEIGHTS[(seed - 1) % 3]
    kind = (seed - 1) // 3
    r = np.random.default_rng(seed + 60)
    m.foot, m.rise = -h, math.hypot(h, CELL) / h
    k = m.pick(9, 6, 4, 2)
    # Humps that are the same at every level of detail, and nothing at the sides,
    # where the next cell goes on. No hollows: the ground of the battle is there.
    waves = [(r.uniform(1.0, 3.2), r.uniform(1.0, 3.0), r.uniform(0, 6.3), r.uniform(0.10, 0.22)) for _ in range(5)]
    def at(u, v):
        bump = sum(high * math.sin(a * 2.2 * u + b * 2.2 * v + c) for a, b, c, high in waves) * math.sin(math.pi * min(max(u, 0), 1)) ** 0.5
        # The fan at the bottom, and a bite out of the top.
        y = 3.3 - 5.5 * v
        slope = -h * min((y + 2.0) / 4.0, 1.0)
        fan = 0.55 * math.exp(-((y - 2.2) / 1.1) ** 2) * (1 if y < 3.2 else 0.3)
        return vec(2.02 - 4.04 * u, y, max(slope, -h) + 0.16 + 0.8 * max(bump, -0.06) + fan)
    for i in range(k):
        for j in range(k):
            p = [at(i / k, j / k), at((i + 1) / k, j / k), at((i + 1) / k, (j + 1) / k), at(i / k, (j + 1) / k)]
            # Hollows between the stones, where the packing ran out.
            u, v = (i + 0.5) / k, (j + 0.5) / k
            earth = math.sin(6.1 * u + seed) * math.sin(8.3 * v + 2.0 * seed) + r.uniform(-0.55, 0.55) > 0.42 and 0.15 < u < 0.85
            dark = r.uniform(0.85, 1.0)
            m.panel(*p, "rock", uv=(i / k, j / k, (i + 1) / k, (j + 1) / k), shade=(0.10 * dark, 0.34 * dark) if earth else (0.44 * dark, 0.72 * dark))
    z = lambda x, y: at((2.02 - x) / 4.04, (3.3 - y) / 5.5)[2]
    # The large ones of its face rolled furthest.
    many = 1 + h / 9
    for count, low, high, far in ((m.pick(20, 13, 7, 3), 0.30, 0.62, (0.6, 5.0)), (m.pick(70, 30, 8, 0), 0.10, 0.30, (-1.9, 4.6))):
        for _ in range(int(count * many)):
            x, y = r.uniform(-1.9, 1.9), r.uniform(0, 1) ** 0.8 * (far[1] - far[0]) + far[0]
            g = r.uniform(low, high) * (1 if y < 3.6 else 0.7)
            a, b = r.uniform(0, math.tau), r.uniform(-0.5, 0.5)
            s = vec(math.cos(a) * math.cos(b), math.sin(a) * math.cos(b), math.sin(b))
            t = vec(-math.sin(a), math.cos(a), r.uniform(-0.3, 0.3))
            floor = z(x, min(y, 3.3)) if y < 3.3 else -h
            m.block(vec(x, y, floor + g * 0.16), s * g, t * g * r.uniform(0.6, 0.9), np.cross(s, t) * g * r.uniform(0.45, 0.7), "stone", shade=(0.40, 0.92))
    for _ in range(m.pick(16, 9, 3, 0)):
        # Earth of the core ran down in heaps.
        x, y, g = r.uniform(-1.5, 1.5), r.uniform(-1.6, 3.2), r.uniform(0.25, 0.6)
        a = r.uniform(0, math.tau)
        m.block(vec(x, y, z(x, y) - 0.02), vec(math.cos(a), math.sin(a), -0.2) * g, vec(-math.sin(a), math.cos(a), 0.15) * g * 0.8, Z * g * 0.28, "soil", shade=(0.30, 0.55))
    if m.detail < 2:
        for q in range(5):
            x, y, a = r.uniform(-1.6, 1.6), r.uniform(-1.4, 2.6), r.uniform(0, math.pi)
            m.block(vec(x, y, z(x, y) + 0.22), vec(math.cos(a), math.sin(a), r.uniform(-0.1, 0.4)) * r.uniform(0.5, 1.1), vec(-math.sin(a), math.cos(a), 0) * 0.08, Z * 0.08, "beam", shade=(0.6, 0.8))
        stones(m, m.pick(12, 6), (-1.8, 1.8, -1.5, 3.4), 0.17, z, seed, region="tiles")
    if kind > 1 and m.detail < 3:
        # Steps of stones that still hang on to the wall beside it.
        side = 1 if kind == 2 else -1
        n = np.array((0.0, h, CELL)) / math.hypot(h, CELL)
        plane = lambda u, v, out: vec(side * (2.0 - CELL * u), 2.0 - CELL * v, -h + h * v) + n * out
        left = lambda v: 0.10 + 0.30 * (1 - v) + 0.07 * math.sin(v * 9 + seed) + 0.05 * math.sin(v * 23 + 2 * seed)
        rows = max(3, round(math.hypot(h, CELL) / m.pick(0.62, 0.9, 1.6)))
        for j in range(rows):
            v0, v1 = j / rows, (j + 1) / rows
            u = left((v0 + v1) / 2)
            p = [plane(0, v0, 0.42), plane(u, v0, 0.42), plane(u, v1, 0.42), plane(0, v1, 0.42)]
            m.panel(*(p if side > 0 else p[::-1]), "ishigaki", shade=(0.72, 0.95), normal=n)
            # The broken end of the course.
            q = [plane(u, v0, 0.42), plane(u, v0, -0.3), plane(u, v1, -0.3), plane(u, v1, 0.42)]
            m.panel(*(q if side > 0 else q[::-1]), "stone", shade=(0.35, 0.6))
    return m


def parapet(detail, seed):
    """A plastered dobei with loopholes and a little roof, one cell long, on the
    outer edge of the wall's top. Seeds: whole, shot through, burnt, chipped."""
    m = Plant(detail, seed)
    y, thick, top = -2.0 - 0.32, 0.14, 1.55
    if seed == 3:
        for k in range(5):
            x, tall = -1.8 + 0.9 * k, (1.1, 0.35, 0.8, 0.25, 1.3)[k]
            m.block(vec(x, y, tall / 2), X * 0.07, Y * 0.07, Z * tall / 2, "beam", shade=(0.25, 0.35))
        m.block(vec(0, y, 0.10), X * 2.0, Y * 0.2, Z * 0.14, "mud_wall", shade=(0.30, 0.38))
        m.block(vec(-0.6, y - 0.5, 0.12), vec(0.95, 0.35, 0.05), vec(-0.03, 0.08, 0), Z * 0.07, "beam", shade=(0.2, 0.3))
        return m
    if seed == 4:
        m.holes = [(vec(-0.95, y + 0.35, 1.62), 0.62), (vec(1.55, y - 0.25, 1.72), 0.50), (vec(0.70, y + 0.12, 0.92), 0.42)]
        m.whole = True
        stones(m, m.pick(6, 3, 0, 0), (-1.6, 1.8, y - 0.9, y + 0.1), 0.13, seed=6, region="tiles")
        m.whole = False
    holes = [(-1.25, "square"), (0.0, "slot"), (1.25, "square")]
    parts = [(-2.0, 2.0, 0.0, top)]
    if seed == 2:
        # A ball went through the middle and took the roof along.
        parts = [(-2.0, -0.75, 0.0, top), (-0.75, 0.55, 0.0, 0.55), (0.55, 2.0, 0.0, top * 0.85)]
    for x0, x1, z0, z1 in parts:
        c, w = (x0 + x1) / 2, (x1 - x0) / 2
        m.block(vec(c, y, 0.24), X * w, Y * (thick + 0.05), Z * 0.26, "stone", shade=(0.6, 0.75))
        m.block(vec(c, y, (z1 + 0.45) / 2), X * w, Y * thick, Z * (z1 - 0.45) / 2, "white", shade=(0.72, 0.88))
        if z1 >= top and m.detail < 3:
            for s in (1, -1):
                a, b = vec(c + s * (w + 0.0), y + s * 0.46, z1 - 0.06), vec(c - s * (w + 0.0), y + s * 0.46, z1 - 0.06)
                # A cell has a whole number of tiles, so that they go on in the next.
                size = METRES["tiles"]
                fit = lambda x: x / CELL * 13 * size / 14
                quad(m, [a, b, vec(b[0], y, z1 + 0.28), vec(a[0], y, z1 + 0.28)], [(fit(q[0]) / size, v) for q, v in ((a, 0), (b, 0), (b, -0.57 / size), (a, -0.57 / size))], "tiles", Y * s + Z)
                trim(m, a - Z * 0.20, b - Z * 0.20, b, a, "eave", Y * s, (fit(a[0]), fit(b[0])), (0.7, 0.9))
            m.block(vec(c, y, z1 + 0.30), X * w, Y * 0.10, Z * 0.08, "tiles", shade=(0.7, 0.9))
        elif z1 >= top:
            m.block(vec(c, y, z1 + 0.10), X * w, Y * 0.40, Z * 0.12, "tiles", shade=(0.7, 0.9))
    if m.detail < 2:
        for x, kind in holes:
            if seed == 2 and abs(x) < 1:
                continue
            a, b = (0.12, 0.13) if kind == "square" else (0.065, 0.30)
            for s in (1, -1):
                f = y + s * (thick + 0.006)
                m.panel(vec(x + s * a, f, 1.02 - b), vec(x - s * a, f, 1.02 - b), vec(x - s * a, f, 1.02 + b), vec(x + s * a, f, 1.02 + b), "dark", passes=SEEN, normal=Y * s)
        # Props behind it, on the defenders' side.
        for x in (-1.9, 1.9):
            m.block(vec(x, y - 0.35, 0.65), X * 0.06, vec(0, 0.32, 0.62), vec(0, 0.05, -0.03), "beam", shade=(0.7, 0.8))
    if seed == 2:
        stones(m, m.pick(7, 4, 2, 0), (-1.0, 0.9, y - 0.9, y + 0.5), 0.2, seed=5, region="white")
    return m


def ramp(detail, seed):
    """The way up to a gate, two cells wide, from the wall's foot. Its middle top
    edge is the origin; it runs out along +y. The sides are as steep as walls."""
    m, h = wall_plant(detail, seed)
    long, half = h * RAMP_RUN, GATE_CELLS * CELL / 2
    n = max(2, round(long / m.pick(2.0, 4.0, 8.0, 12.0)))
    drop = lambda y: -h * y / long
    for k in range(n):
        y0, y1 = long * k / n, long * (k + 1) / n
        for s in (1, -1):
            a, b = (0, half * s) if s > 0 else (half * s, 0)
            m.panel(vec(b, y1, drop(y1) + 0.05), vec(a, y1, drop(y1) + 0.05), vec(a, y0, drop(y0) + 0.05), vec(b, y0, drop(y0) + 0.05), "soil", uv=(0, 0, 1, 1), shade=(1.7, 1.7))
    for k in range(round(long / CELL)):
        y0, y1 = CELL * k, CELL * (k + 1)
        for s in (1, -1):
            # The side: from the edge down to the ground a cell further out. The
            # ground is folded one way or the other; this is the higher of the two.
            low0, low1 = vec(s * (half + CELL), y0, -h), vec(s * (half + CELL), y1, -h)
            top0, top1 = vec(s * half, y0, drop(y0)), vec(s * half, y1, drop(y1))
            for p in ([low1, low0, top0, top0], [low1, top0, top1, top1]):
                nn = np.cross(p[1] - p[0], p[2] - p[0])
                if np.linalg.norm(nn) < 1e-9:
                    continue
                nn = -s * nn / np.linalg.norm(nn)
                p = [q + nn * PROUD for q in p]
                if s > 0:
                    p = [p[1], p[0], p[2], p[2]]
                m.panel(*p, "ishigaki", shade=(0.75, 0.9), normal=nn)
    # Beside the gate the wall's face runs out into the ramp: of its cell only
    # the outer far corner is down.
    k = m.pick(4, 3, 2, 1)
    for s in (1, -1):
        surf = lambda u, v: vec(s * (half + CELL * u), -CELL * (1 - v), -h * max(0, u + v - 1)) + vec(s, 1, 1) * PROUD * 0.6
        for i in range(k):
            for j in range(k):
                q = [surf(i / k, (j + 1) / k), surf((i + 1) / k, (j + 1) / k), surf((i + 1) / k, j / k), surf(i / k, j / k)]
                if s > 0:
                    q = [q[1], q[0], q[3], q[2]]
                nn = np.cross(q[1] - q[0], q[3] - q[0])
                m.panel(*q, "ishigaki", shade=(0.75, 0.9), normal=nn / max(np.linalg.norm(nn), 1e-9))
    if m.detail < 3:
        # Kerbs, and logs across the way to hold the earth.
        for s in (1, -1):
            m.block(vec(s * (half - 0.05), long / 2, -h / 2 + 0.10), vec(0, long / 2, -h / 2), X * 0.20, vec(0, 0.05, 0.12), "stone", shade=(0.7, 0.85))
        if m.detail < 2:
            steps = int(long / 1.6)
            for k in range(1, steps):
                y = long * k / steps
                m.block(vec(0, y, drop(y) + 0.07), X * (half - 0.3), Y * 0.09, Z * 0.09, "beam", shade=(0.7, 0.9))
    return m


def gatehouse(detail, seed):
    """A yagura-mon over a way of two cells: great posts, two leaves, and a storey
    of white walls above. Seeds: shut, open, burnt; battered, broken in; and with
    its roof burnt open, shut and open; then its bare frame."""
    m = Plant(detail, seed)
    half, lintel = 3.75, 4.0
    if seed == 3:
        for s in (1, -1):
            m.block(vec(s * half, 0.2, 1.3), X * 0.34, Y * 0.30, Z * 1.35, "beam", shade=(0.18, 0.28))
            m.block(vec(s * 4.7, 0, 0.5), X * 0.7, Y * 1.5, Z * 0.7, "ishigaki", shade=(0.35, 0.5))
        m.block(vec(-1.2, -0.7, 0.40), vec(2.3, 0.5, 0.25), vec(-0.06, 0.24, 0), Z * 0.24, "beam", shade=(0.18, 0.30), bottom=True)
        m.block(vec(3.2, 1.0, 0.75), vec(0.7, 1.4, 0.55), vec(0.2, -0.1, 0), Z * 0.18, "beam", shade=(0.18, 0.30), bottom=True)
        stones(m, m.pick(20, 10, 5, 2), (-4.6, 4.6, -1.8, 1.8), 0.35, seed=9, region="tiles")
        return m
    if seed == 8:
        for s in (1, -1):
            m.block(vec(s * half, 0.55, lintel / 2), X * 0.34, Y * 0.28, Z * lintel / 2, "beam", shade=(0.14, 0.26))
            m.block(vec(s * half, -1.35, lintel / 2), X * 0.22, Y * 0.22, Z * lintel / 2, "beam", shade=(0.12, 0.24))
            m.block(vec(s * 4.95, -0.3, 1.9), X * 0.95, Y * 1.45, Z * 2.1, "ishigaki", shade=(0.40, 0.22))
            # What is left of the leaves hangs from their irons.
            m.charred, m.holes = True, [(vec(0.2, 0.5, 2.9), 1.7), (vec(-2.3, 0.5, 0.9), 0.8), (vec(1.9, 0.5, 0.7), 0.7)]
            m.block(vec(s * 1.68, 0.50, 1.88), X * 1.68, Y * 0.07, Z * 1.84, "planks", shade=(0.18, 0.12))
            m.holes = ()
        m.block(vec(0, 0.55, lintel + 0.05), X * 5.6, Y * 0.40, Z * 0.34, "beam", shade=(0.14, 0.24), bottom=True)
        m.block(vec(0, -0.4, lintel + 0.46), X * 5.7, Y * 1.95, Z * 0.10, "planks", shade=(0.14, 0.2), bottom=True)
        embers(m, 5.3, 1.7, lintel + 0.56, 8, 0.5)
        frame(m, 5.4, 1.7, lintel + 0.55, lintel + 3.0, lintel + 4.7, 8, 0.25, over=1.1, hip=0.9, at=vec(0, -0.4, 0))
        return m
    if seed > 5:
        m.charred = True
        m.holes = [(vec(2.7, 0.9, 7.9), 1.9), (vec(-4.3, -1.0, 7.3), 1.5), (vec(-1.7, 1.4, 5.7), 0.95), (vec(3.9, -2.2, 5.6), 1.0)]
    for s in (1, -1):
        m.block(vec(s * half, 0.55, lintel / 2), X * 0.36, Y * 0.30, Z * lintel / 2, "beam", shade=(0.75, 0.95))
        m.block(vec(s * half, -1.35, lintel / 2), X * 0.24, Y * 0.24, Z * lintel / 2, "beam", shade=(0.65, 0.85))
        pier = vec(s * 4.95, -0.3, 1.9)
        m.block(pier, X * 0.95, Y * 1.45, Z * 2.1, "ishigaki", shade=(0.75, 0.9))
        if m.detail < 3:
            for x in (1, -1):
                for y in (1, -1):
                    quoins(m, lambda f: pier + vec(x * 0.95, y * 1.45, -2.1 + 4.2 * f), x, y, 7, 3 + x, 0.03, (0.95, 0.55))
        if m.detail < 2:
            # Shoes and bands of iron on the great posts.
            for z in (0.30, 1.45, 2.60, 3.55):
                for out, wide in ((Y, X * 0.37), (X * -s, Y * 0.31)):
                    c = vec(s * half, 0.55, z) + out * (0.305 if out is Y else 0.365)
                    trim(m, c - wide - Z * 0.09, c + wide - Z * 0.09, c + wide + Z * 0.09, c - wide + Z * 0.09, "iron", out, passes=SEEN)
    # The kabuki, the great beam over the way, and the floor of the storey on joists.
    m.block(vec(0, 0.55, lintel + 0.05), X * 5.6, Y * 0.42, Z * 0.36, "beam", shade=(0.7, 0.95), bottom=True)
    m.block(vec(0, -0.4, lintel + 0.46), X * 5.9, Y * 2.05, Z * 0.10, "planks", shade=(0.6, 0.8), bottom=True)
    if m.detail < 2:
        for s in (1, -1):
            c = vec(s * half, 0.98, lintel + 0.05)
            trim(m, c - X * 0.42 - Z * 0.30, c + X * 0.42 - Z * 0.30, c + X * 0.42 + Z * 0.30, c - X * 0.42 + Z * 0.30, "iron", Y, passes=SEEN)
        for k in range(m.pick(13, 7)):
            x = -5.6 + 11.2 * k / (m.pick(13, 7) - 1)
            m.block(vec(x, 1.55, lintel + 0.27), X * 0.09, Y * 0.62, Z * 0.10, "beam", shade=(0.6, 0.8), bottom=True)
    # The leaves: planks under straps of iron with studs.
    shut = seed in (1, 4, 6)
    if seed in (4, 6):
        # Where the ram struck, and axes.
        keep, m.holes = m.holes, [(vec(0.15, 0.5, 1.55), 0.85), (vec(-1.75, 0.5, 2.5), 0.55), (vec(2.1, 0.5, 0.75), 0.50)]
    for s in (1, -1):
        wide = half - 0.38
        if seed == 5:
            broken_leaf(m, s, wide)
            continue
        if shut:
            c, along, out = vec(s * wide / 2, 0.50, 1.88), X * wide / 2, Y
        else:
            c, along, out = vec(s * (half - 0.42), 0.40 - wide / 2, 1.88), Y * wide / 2, X
        m.block(c, along, out * 0.08, Z * 1.84, "planks", shade=(0.55, 0.75))
        if m.detail < 3:
            for z in (-1.45, -0.50, 0.45, 1.40):
                for o in (1, -1):
                    q = c + Z * z + out * 0.10 * o
                    trim(m, q - along * 0.99 - Z * 0.12, q + along * 0.99 - Z * 0.12, q + along * 0.99 + Z * 0.12, q - along * 0.99 + Z * 0.12, "iron", out * o, passes=SEEN)
    if shut and m.detail < 2:
        m.block(vec(0, 0.32, 1.9), X * (half - 0.3), Y * 0.10, Z * 0.13, "beam", shade=(0.7, 0.9))
        # A frame to each leaf, and a wicket in one of them.
        for s in (1, -1):
            for x in (0.10, half - 0.46):
                m.block(vec(s * x, 0.60, 1.88), X * 0.09, Y * 0.05, Z * 1.84, "beam", shade=(0.6, 0.8))
        for x in (1.0, 2.1):
            m.block(vec(x, 0.62, 0.85), X * 0.05, Y * 0.05, Z * 0.85, "beam", shade=(0.5, 0.7))
        m.block(vec(1.55, 0.62, 1.70), X * 0.60, Y * 0.05, Z * 0.06, "beam", shade=(0.5, 0.7))
    if seed in (4, 6):
        m.holes = keep
        r = np.random.default_rng(31)
        for k in range(m.pick(9, 5, 3, 0)):
            # Splinters: still in place, or on the ground before it.
            x, a = r.uniform(-1.0, 1.3), r.uniform(-0.5, 0.5)
            c = vec(x, 0.62, r.uniform(0.7, 2.4)) if k % 2 else vec(x * 1.8, r.uniform(1.0, 2.0), 0.08)
            up = vec(math.sin(a), 0.1, math.cos(a)) if k % 2 else vec(math.cos(a), math.sin(a), 0.05)
            m.block(c, np.cross(up, Y if k % 2 else Z) * 0.09, (Y if k % 2 else Z) * 0.03, up * r.uniform(0.3, 0.65), "beam", shade=(0.8, 1.0))
    low, high = lintel + 0.55, lintel + 3.0
    at = vec(0, -0.4, 0)
    walls(m, 5.5, 1.75, low, high, "castle", at)
    hollow(m, 5.5, 1.75, low, high, at)
    hip_and_gable(m, (6.95, 3.2), high - 0.28, (5.35, 1.6), high + 0.62, high + 1.72, (5.5, 1.75, high - 0.02), at, 0.45, ("stone", 0.75), curl=0.45)
    return m


def broken_leaf(m, s, wide):
    """A leaf of a gate that was broken in: one hangs from a hinge, the other lies
    on the ground behind."""
    if s > 0:
        out, up = unit(vec(1, 0.35, 0.10)), unit(vec(-0.16, 0.05, 1))
        along = unit(np.cross(up, out))
        c = vec(3.30, 0.25, 1.80) - along * wide / 2 * np.sign(along[1])
    else:
        out, along, up = vec(0.06, 0.03, 1), unit(vec(1, 0.25, 0)), unit(vec(-0.25, 1, 0))
        c = vec(-1.7, -1.5, 0.14)
    m.holes = [(c + up * 0.5 + along * 0.7, 0.75), (c - up * 1.5 - along * 0.9, 0.6)]
    m.block(c, along * wide / 2, out * 0.08, up * 1.84, "planks", shade=(0.55, 0.75))
    if m.detail < 3:
        for z in (-1.45, -0.50, 0.45, 1.40):
            for o in (1, -1):
                q = c + up * z + out * 0.10 * o
                trim(m, q - along * wide * 0.49 - up * 0.12, q + along * wide * 0.49 - up * 0.12, q + along * wide * 0.49 + up * 0.12, q - along * wide * 0.49 + up * 0.12, "iron", out * o, passes=SEEN)
    m.holes = ()
    r = np.random.default_rng(40 + s)
    for _ in range(m.pick(9, 5, 3, 1)):
        a = r.uniform(0, math.pi)
        m.block(vec(r.uniform(-3, 3), r.uniform(-2.8, 1.6), 0.09), vec(math.cos(a), math.sin(a), 0.06) * r.uniform(0.3, 0.9), vec(-math.sin(a), math.cos(a), 0) * 0.10, Z * 0.035, "beam", shade=(0.75, 0.95))


def tower(detail, seed):
    """A corner yagura of two by two cells. Men stand between the posts of its
    open ground floor behind breast-high boards. Seeds: whole, burnt down; shot at,
    and with its roof burnt open; its bare frame; shot down."""
    m = Plant(detail, seed)
    w = 3.55
    if seed == 2:
        for k, (x, y) in enumerate(((1, 1), (-1, 1), (1, -1), (-1, -1), (0, 1), (1, 0))):
            tall = (1.6, 0.7, 2.3, 1.1, 0.5, 1.9)[k]
            m.block(vec(x * w, y * w, tall / 2), X * 0.17, Y * 0.17, Z * tall / 2, "beam", shade=(0.18, 0.28))
        r = np.random.default_rng(8)
        for _ in range(m.pick(12, 8, 5, 3)):
            a, l = r.uniform(0, math.pi), r.uniform(0.8, 2.0)
            m.block(vec(r.uniform(-2.6, 2.6), r.uniform(-2.6, 2.6), r.uniform(0.12, 0.6)), vec(math.cos(a), math.sin(a), 0.1) * l, vec(-math.sin(a), math.cos(a), 0) * 0.12, Z * 0.12, "beam", shade=(0.2, 0.32))
        stones(m, m.pick(16, 9, 5, 2), (-3.4, 3.4, -3.4, 3.4), 0.34, seed=4, region="tiles")
        return m
    if seed == 5:
        embers(m, w, w, 0.0, 5, 0.6)
        frame(m, w, w, 0.0, 2.7, None, 51, 0.0, thick=0.16)
        frame(m, w, w, 2.8, 5.3, None, 52, 0.3, "castle", thick=0.14)
        frame(m, 2.6, 2.6, 5.35, 8.2, 10.0, 53, 0.25, "castle", over=1.2, hip=0.9)
        for s in (1, -1) if m.detail < 3 else ():
            # Stumps of the lower roof's rafters.
            for x in np.linspace(-3.4, 3.4, m.pick(9, 7, 4, 2)):
                if (x * 7.3 + s) % 1 < 0.7:
                    beam(m, vec(x, s * 4.6, 4.9), vec(x * 0.8, s * 2.7, 6.2), 0.07)
                    beam(m, vec(s * 4.6, x, 4.9), vec(s * 2.7, x * 0.8, 6.2), 0.07)
        return m
    if seed == 6:
        wreck(m, w, w, 2.5, 61, "white", 0.0, 1.25)
        return m
    if seed == 3:
        m.holes = [(vec(w, 1.0, 4.1), 1.15), (vec(0.4, w, 3.9), 0.95), (vec(2.9, 3.4, 5.5), 1.35), (vec(0.9, 2.6, 7.2), 0.80), (vec(-1.6, 2.9, 8.4), 1.10), (vec(3.5, 2.1, 0.8), 0.6)]
    elif seed == 4:
        m.charred = True
        m.holes = [(vec(1.9, 0.4, 9.2), 2.2), (vec(-2.9, 3.5, 5.6), 1.5), (vec(1.3, w, 4.0), 1.1), (vec(4.0, -1.8, 5.5), 1.3), (vec(-1.5, -2.6, 7.3), 0.9)]
    ceiling = 2.7
    for x in (-1, 0, 1):
        for y in (-1, 0, 1):
            if x or y:
                m.block(vec(x * w, y * w, ceiling / 2), X * 0.16, Y * 0.16, Z * ceiling / 2, "beam", shade=(0.7, 0.9))
    # Boards on the two outer sides, +x and +y.
    m.block(vec(0, w, 0.62), X * w, Y * 0.07, Z * 0.62, "planks", shade=(0.6, 0.8))
    m.block(vec(w, 0, 0.62), X * 0.07, Y * w, Z * 0.62, "planks", shade=(0.6, 0.8))
    m.block(vec(0, 0, ceiling), X * (w + 0.3), Y * (w + 0.3), Z * 0.14, "planks", shade=(0.5, 0.75), bottom=True)
    if m.detail < 2:
        # Braces between the posts, and the ends of the joists.
        for x in (-1, 0, 1):
            for y in (-1, 1):
                for s in (1, -1):
                    if abs(x + s) > 1:
                        continue
                    for turn in (0, 1):
                        p, q = vec(x * w, y * w, ceiling - 0.75), vec(x * w + s * 0.75, y * w, ceiling - 0.1)
                        if turn:
                            p, q = p[[1, 0, 2]], q[[1, 0, 2]]
                        pole(m, p, q, 0.07, "beam", 4)
    at = vec(0, 0, 0)
    walls(m, w, w, ceiling + 0.1, ceiling + 2.6, "castle", at)
    hollow(m, w, w, ceiling + 0.1, ceiling + 2.6)
    skirt(m, (w + 1.3, w + 1.3), ceiling + 2.3, (2.6, 2.6), ceiling + 3.6, (w, w, ceiling + 2.58), at)
    walls(m, 2.6, 2.6, ceiling + 3.3, ceiling + 5.5, "castle", at)
    hollow(m, 2.6, 2.6, ceiling + 3.3, ceiling + 5.5)
    hip_and_gable(m, (3.9, 3.9), ceiling + 5.2, (2.0, 2.0), ceiling + 6.2, ceiling + 7.5, (2.6, 2.6, ceiling + 5.48), at, 0.45, ("stone", 0.7), curl=0.45)
    if m.detail < 3:
        # Gables on the two outer sides.
        gable(m, vec(0, 4.45, ceiling + 2.42), Y, 1.55, 1.25, 1.9)
        gable(m, vec(4.45, 0, ceiling + 2.42), X, 1.55, 1.25, 1.9)
    if m.detail < 2:
        drop_bay(m, vec(w - 0.72, w, ceiling + 0.12), Y, 0.72, 1.25, X)
        drop_bay(m, vec(w, w - 0.72, ceiling + 0.12), X, 0.72, 1.25, Y)
    return m


def drop_bay(m, c, out, half, high, corner, reach=0.45):
    """An ishi-otoshi: a bay that opens downwards, for stones on men at the foot
    of the wall. `c`: the middle of its foot, on the wall; `corner`: which way the
    wall ends, where it meets another bay."""
    side = np.cross(out, Z)
    end = np.dot(side, corner)
    p = lambda s, z, o: c + side * s * (half + (o if s * end > 0 else 0)) + Z * z + out * o
    m.panel(p(1, 0, reach), p(-1, 0, reach), p(-1, high, 0.03), p(1, high, 0.03), "white", shade=(0.85, 0.7))
    for s in (1, -1):
        q = [p(s, 0, reach), p(s, 0, 0), p(s, high, 0.03), p(s, high, 0.03)]
        m.panel(*(q if s < 0 else [q[1], q[0], q[2], q[2]]), "white", shade=(0.75, 0.65), normal=side * s)
    m.block(c + out * reach / 2 + corner * reach / 2 + Z * 0.02, side * (half + reach / 2 + 0.04), out * (reach / 2 + 0.05), Z * 0.07, "beam", shade=(0.3, 0.42), bottom=True)


BASE = 3.0
KEEPS = (
    [(7.6, 6.6, BASE, 3.8), (6.0, 5.1, BASE + 5.0, 3.4), (4.4, 3.6, BASE + 9.6, 3.0)],
    [(8.2, 7.4, BASE, 4.2), (7.0, 6.2, BASE + 5.4, 3.8), (5.7, 5.0, BASE + 10.4, 3.5), (4.5, 3.8, BASE + 15.0, 3.2), (3.4, 2.8, BASE + 19.2, 2.9)],
)


def tenshu(detail, seed):
    """The keep, five by five cells, of three storeys or five. It closes the top
    of a castle; nobody goes in. Then both shot at, and shot to pieces; both on
    fire, their roofs open; and their bare frames."""
    m = Plant(detail, seed)
    worn, seed = (seed - 1) // 2, (seed - 1) % 2 + 1
    floors = KEEPS[seed - 1]
    base(m, seed)
    if worn == 4:
        a, b, z, _ = floors[0]
        embers(m, a, b, z, seed, 1.5)
        for k, (a, b, z, tall) in enumerate(floors):
            last = k == len(floors) - 1
            up = z + tall if last else floors[k + 1][2] + 0.1
            frame(m, a, b, z, up, z + tall + 3.0 if last else None, 80 + 10 * seed + k, 0.16, "castle", thick=0.19, over=1.4, hip=a * 0.3)
            if last:
                break
            a1, b1 = floors[k + 1][:2]
            # The rafters of the roofs between the storeys.
            for s in (1, -1) if m.detail < 3 else ():
                for x in np.linspace(-1, 1, m.pick(9, 7, 4, 2)):
                    lot = (x * 5.77 + 0.37 * s + 0.61 * k) % 1
                    if lot < 0.72:
                        e = 1.0 - 0.45 * (lot < 0.2)
                        for p, q in ((vec(x * (a + 1.2), s * (b + 1.4), z + tall - 0.3), vec(x * a1, s * b1, up + 0.5)), (vec(s * (a + 1.4), x * (b + 1.2), z + tall - 0.3), vec(s * a1, x * b1, up + 0.5))):
                            beam(m, q + (p - q) * e, q, 0.09)
        return m
    if worn:
        m.charred, m.holes, m.coarse = worn == 3, keep_holes(floors, worn > 1), 1.7
    top = len(floors) - 1
    for k, (a, b, z, tall) in enumerate(floors):
        walls(m, a, b, z, z + tall, "castle", vec(0, 0, 0))
        hollow(m, a, b, z, z + tall)
        low, eave, wall = (a + EAVES, b + EAVES), z + tall - 0.32, (a, b, z + tall - 0.02)
        if k == top:
            balcony(m, a, b, z + 0.80)
            hip_and_gable(m, low, eave, (a * 0.74, b * 0.62), z + tall + 1.35, z + tall + 3.0, wall, finial=("gilt", 1.5))
            break
        a1, b1, z1, _ = floors[k + 1]
        skirt(m, low, eave, (a1, b1), z1 + 0.6, wall)
        if m.detail > 2:
            continue
        # Gables, of another kind and on other sides from roof to roof.
        for s in (1, -1):
            front, flank = (Y * s, b + EAVES - 0.45), (X * s, a + EAVES - 0.45)
            foot = Z * (eave + 0.12)
            great = min(z1 + floors[k + 1][3] - eave - 0.9, 0.40 * a)
            if k == 0:
                gable(m, front[0] * front[1] + foot, front[0], 0.50 * a, great, 2.8, face="lattice", board=0.42)
                gable(m, flank[0] * flank[1] + foot, flank[0], 0.36 * b, great * 0.66, 2.6)
            elif k == 1 and top > 2:
                for x in (1, -1):
                    gable(m, front[0] * front[1] + foot + X * x * 2.55, front[0], 1.95, 1.55, 2.6)
                gable(m, flank[0] * flank[1] + foot, flank[0], 0.52 * b, great * 0.9, 2.8, face="lattice", board=0.42)
            elif k < 3:
                gable(m, front[0] * front[1] + foot + Z * 0.05, front[0], 0.46 * a, 1.25, 2.8, wavy, rows=m.pick(10, 7, 4), board=0.42)
                gable(m, flank[0] * flank[1] + foot, flank[0], 0.42 * b, 1.45, 2.6)
    if m.detail < 3:
        a, b = floors[0][:2]
        for x in (1, -1):
            for y in (1, -1):
                drop_bay(m, vec(x * (a - 0.85), y * b, BASE + 0.1), Y * y, 0.85, 1.6, X * x)
                drop_bay(m, vec(x * a, y * (b - 0.85), BASE + 0.1), X * x, 0.85, 1.6, Y * y)
        # Steps to a door under a roof of its own.
        n = m.pick(10, 7, 3)
        for k in range(n):
            up, away = BASE * (k + 1) / n, b + 0.55 + 2.7 * (1 - (k + 1) / n)
            m.block(vec(0, (away + b) / 2, up / 2 - 0.1), X * 1.7, Y * (away - b) / 2, Z * (up / 2 + 0.1), "stone", shade=(0.55, 0.85))
        for x in (1, -1):
            m.block(vec(x * 1.35, b + 0.42, BASE + 1.25), X * 0.12, Y * 0.12, Z * 1.25, "beam", shade=(0.35, 0.5))
            m.block(vec(x * 0.62, b + 0.05, BASE + 1.15), X * 0.60, Y * 0.05, Z * 1.15, "planks", shade=(0.35, 0.5))
            if m.detail < 2:
                for z in (0.35, 1.15, 1.95):
                    c = vec(x * 0.62, b + 0.11, BASE + z)
                    trim(m, c - X * 0.58 - Z * 0.09, c + X * 0.58 - Z * 0.09, c + X * 0.58 + Z * 0.09, c - X * 0.58 + Z * 0.09, "iron", Y, passes=SEEN)
        gable(m, vec(0, b + 1.0, BASE + 2.55), Y, 2.0, 0.85, 1.1, wavy, rows=m.pick(10, 6, 4), over=0.3, board=0.26, cap=0.12)
    return m


# How far the keep's roofs reach over its walls.
EAVES = 1.7


def base(m, seed):
    """The stone base of a keep, its corners held by long stones."""
    w, d = KEEPS[seed - 1][0][0] + 0.5, KEEPS[seed - 1][0][1] + 0.5
    m.rise = 1.25
    stone_base(m, 9.8, 9.4, -0.2, w, d, BASE)
    bent = lambda f: (1 - f) ** 1.8
    rows = m.pick(4, 3, 2, 1)
    def edge(f):
        # On the straight pieces that stone_base makes of the curve.
        k = min(int(f * rows), rows - 1)
        t = f * rows - k
        g = bent(k / rows) * (1 - t) + bent((k + 1) / rows) * t
        return vec(w + (9.8 - w) * g, d + (9.4 - d) * g, -0.2 + (BASE + 0.2) * f)
    for x in (1, -1):
        for y in (1, -1):
            quoins(m, lambda f: edge(f) * vec(x, y, 1), x, y, 6, 7 + x + 2 * y, 0.06, (1.5, 0.8))


def tenshu_ruin(detail, seed):
    """Its stone base stands; on it, posts and a heap of tiles. Then both shot down."""
    m = Plant(detail, seed)
    if seed > 2:
        seed -= 2
        base(m, seed)
        w, d = KEEPS[seed - 1][0][0], KEEPS[seed - 1][0][1]
        wreck(m, w * 0.98, d * 0.98, 4.6 + 0.9 * seed, 90 + seed, "white", BASE, 2.2)
        return m
    w, d = KEEPS[seed - 1][0][0], KEEPS[seed - 1][0][1]
    r = np.random.default_rng(seed + 20)
    base(m, seed)
    for x in np.linspace(-w, w, 6):
        for y in np.linspace(-d, d, 5):
            if abs(x) < w * 0.99 and abs(y) < d * 0.99 and r.uniform() < 0.6:
                continue
            tall = r.uniform(0.5, 4.6) * (1.25 if seed == 2 else 1)
            lean = vec(r.uniform(-0.09, 0.09), r.uniform(-0.09, 0.09), 1)
            m.block(vec(x, y, BASE) + lean * tall / 2, X * 0.19, Y * 0.19, lean * tall / 2, "beam", shade=(0.28, 0.18))
    for _ in range(m.pick(30, 18, 10, 6)):
        a, l = r.uniform(0, math.pi), r.uniform(1.2, 3.6)
        m.block(vec(r.uniform(-w, w) * 0.8, r.uniform(-d, d) * 0.8, BASE + r.uniform(0.3, 1.9)), vec(math.cos(a), math.sin(a), r.uniform(-0.3, 0.3)) * l, vec(-math.sin(a), math.cos(a), 0) * 0.16, Z * 0.17, "beam", shade=(0.18, 0.30), bottom=True)
    m.core([(vec(0, 0, BASE), w * 0.9, d * 0.9), (vec(0.4, 0, BASE + 1.1), w * 0.6, d * 0.6), (vec(0, 0.3, BASE + 1.7), 0.1, 0.1)], "tiles", m.pick(16, 12, 8, 6), SEEN_AND_SHADOW, 0, 0.42, rough=0.2, leaf=0)
    return m


def barricade(detail, seed):
    """Boards, bundles of bamboo and sacks across a bailey. Seeds: whole, broken,
    hacked at."""
    m = Plant(detail, seed)
    r = np.random.default_rng(seed % 3 + 30)
    if seed != 2:
        for k in range(m.pick(9, 7, 4, 2)):
            n = m.pick(9, 7, 4, 2)
            x = -2 + 4 * (k + 0.5) / n
            tall = 1.35 if seed == 1 else (1.35, 0.55, 1.2, 0.8, 0.3)[k * 2 % 5]
            pole(m, vec(x, 0.35, -0.2), vec(x + r.uniform(-0.05, 0.05) * (1 if seed == 1 else 6), 0.15, tall), 0.17 * (9 / n) ** 0.6, "culm", m.pick(7, 5, 4, 4))
        m.block(*((vec(0, 0.02, 0.95), X * 2.0) if seed == 1 else (vec(-0.7, 0.02, 0.80), vec(1.25, 0, 0.2))), Y * 0.06, Z * 0.10, "planks", shade=(0.7, 0.9))
        m.block(vec(0, 0.02, 0.40), X * 2.0, Y * 0.06, Z * 0.10, "planks", shade=(0.7, 0.9))
        for k in range(m.pick(6, 6, 3, 0)):
            m.block(vec(-1.65 + 0.66 * k, 0.75, 0.18), X * 0.31, Y * 0.20, Z * 0.17, "straw_rope", shade=(0.7, 0.95))
        for x in (-1.5, 1.5):
            m.block(vec(x, -0.45, 0.55), X * 0.06, vec(0, 0.45, 0.55), vec(0, 0.05, -0.04), "beam", shade=(0.7, 0.85))
        return m
    for _ in range(m.pick(12, 8, 5, 3)):
        a, l = r.uniform(-0.8, 0.8), r.uniform(0.5, 1.1)
        c = vec(r.uniform(-1.7, 1.7), r.uniform(-0.9, 0.9), 0.12)
        m.block(c, vec(math.cos(a), math.sin(a), 0.08) * l, vec(-math.sin(a), math.cos(a), 0) * 0.08, Z * 0.07, "planks", shade=(0.5, 0.7))
    return m


def ladder(detail, seed):
    """Against one cell of a wall, on the same grid as `stone_wall`."""
    m, h = Plant(detail, seed), HEIGHTS[seed - 1]
    foot, top = vec(0, 2.35, -h), vec(0, -2.05, 0.75)
    along = top - foot
    n = np.cross(X, along)
    n = n / np.linalg.norm(n) * 0.38
    if n[2] < 0:
        n = -n
    for x in (-0.95, 0.95):
        # Two side by side: men go up in pairs.
        for s in (-0.27, 0.27):
            m.block(foot + n + along / 2 + X * (x + s), X * 0.045, np.cross(X, along / np.linalg.norm(along)) * 0.05, along / 2, "culm", shade=(0.8, 0.9), bottom=True)
        k = int(np.linalg.norm(along) / m.pick(0.38, 0.38, 0.8, 1.6))
        for i in range(1, k):
            m.block(foot + n + along * i / k + X * x, X * 0.29, Y * 0.028, Z * 0.028, "beam", shade=(0.8, 0.9), bottom=True)
    return m


def wheel(m, c, r, axis=X, thick=0.09):
    n = m.pick(14, 10, 8, 6)
    a, b = vec(0, 1, 0), Z
    for s in (1, -1):
        m.disc(c + axis * thick * s, a * r * (1 if s > 0 else -1), b * r, "rings", n, shade=0.75)
    for i in range(n):
        p, q = math.tau * i / n, math.tau * (i + 1) / n
        at = lambda t, s: c + (a * math.cos(t) + b * math.sin(t)) * r + axis * thick * s
        m.panel(at(p, -1), at(q, -1), at(q, 1), at(p, 1), "beam", uv=(0, 0, 0.5, 0.3), shade=(0.7, 0.8))


def ram(detail, seed):
    """A log under a roof of hides, on four wheels, aimed at +y."""
    m = Plant(detail, seed)
    for x in (-0.95, 0.95):
        for y in (-1.5, 1.5):
            wheel(m, vec(x * 1.12, y, 0.42), 0.42)
            m.block(vec(x, y, 1.25), X * 0.07, Y * 0.07, Z * 0.95, "beam")
        m.block(vec(x, 0, 0.55), X * 0.08, Y * 2.0, Z * 0.09, "beam", bottom=True)
    m.limb([vec(0, -2.4, 1.15), vec(0, 2.7, 1.15)], [0.24, 0.26], "bark", m.pick(10, 8, 6, 4), SEEN_AND_SHADOW)
    m.core([(vec(0, 2.55, 0.88), 0.1, 0.1), (vec(0, 2.72, 0.9), 0.30, 0.22), (vec(0, 2.72, 1.4), 0.30, 0.22), (vec(0, 2.6, 1.45), 0.1, 0.1)], "dark", 8, 0, 0, 2.0, leaf=0)
    for s in (1, -1):
        m.panel(vec(s * 1.35, s * 2.2, 1.95), vec(s * 1.35, -s * 2.2, 1.95), vec(0, -s * 2.2, 2.75), vec(0, s * 2.2, 2.75), "hide", shade=(0.8, 1.0))
        m.panel(vec(s * 1.35, -s * 2.2, 1.93), vec(s * 1.35, s * 2.2, 1.93), vec(0, s * 2.2, 2.73), vec(0, -s * 2.2, 2.73), "dark", passes=SEEN)
    if m.detail < 2:
        for y in (-1.2, 1.2):
            for s in (1, -1):
                pole(m, vec(0, y, 2.6), vec(s * 0.2, y, 1.2), 0.03, "straw_rope")
    return m


def cannon(detail, seed):
    """An ozutsu of bronze on a heavy sledge with wheels, aimed at +y."""
    m = Plant(detail, seed)
    n = m.pick(14, 10, 7, 5)
    axis = vec(0, 1.0, 0.10)
    line = [-1.0, -0.92, -0.55, 0.1, 0.9, 1.55, 1.62, 1.75]
    radii = [0.05, 0.25, 0.26, 0.23, 0.20, 0.18, 0.23, 0.22]
    m.limb([vec(0, 0, 1.0) + axis * y for y in line], radii, "gilt", n, SEEN_AND_SHADOW, sway=(0, 0), shade=(0.22, 0.26))
    m.disc(vec(0, 0, 1.0) + axis * 1.76, vec(-1, 0, 0) * 0.13, vec(0, -0.1, 1) * 0.13, "dark", n)
    for x in (-0.36, 0.36):
        m.block(vec(x, -0.35, 0.72), X * 0.08, Y * 1.45, Z * 0.20, "planks", shade=(0.6, 0.85), bottom=True)
        wheel(m, vec(x * 1.7, 0.45, 0.5), 0.5)
        wheel(m, vec(x * 1.7, -1.2, 0.34), 0.34)
    for y in (0.45, -1.2):
        m.block(vec(0, y, 0.46 if y > 0 else 0.34), X * 0.72, Y * 0.07, Z * 0.07, "beam")
    if m.detail < 2:
        for k in range(6):
            c = vec(1.35 + 0.24 * (k % 3), -1.3 + 0.24 * (k // 3), 0.12)
            m.core([(c - Z * 0.12, 0, 0), (c, 0.12, 0.12), (c + Z * 0.12, 0, 0)], "dark", 7, 0, 0, 2.2, leaf=0)
    return m


# Where the arm of the mangonel turns.
PIVOT = 3.1


def mangonel(detail, seed):
    """A frame with a long arm that men haul down by ropes. Seed 1: the frame,
    2: the arm around its pivot, level, the sling towards -y."""
    m = Plant(detail, seed)
    if seed == 2:
        m.limb([vec(0, -4.4, 0), vec(0, 0, 0), vec(0, 1.9, 0)], [0.07, 0.13, 0.15], "beam", m.pick(8, 6, 5, 4), SEEN_AND_SHADOW, sway=(0, 0), shade=(1.0, 1.0))
        m.block(vec(0, 1.9, 0), X * 0.8, Y * 0.08, Z * 0.08, "beam", bottom=True)
        for k in range(m.pick(7, 5, 3, 2)):
            x = -0.7 + 1.4 * k / max(m.pick(7, 5, 3, 2) - 1, 1)
            pole(m, vec(x, 1.9, 0), vec(x * 1.8, 2.2, -2.1), 0.022 * m.pick(1, 1, 1.5, 2), "straw_rope", 4)
        for s in (1, -1):
            pole(m, vec(0, -4.35, 0), vec(s * 0.18, -4.9, -1.2), 0.02, "straw_rope", 4)
        m.block(vec(0, -4.9, -1.22), X * 0.24, Y * 0.18, Z * 0.05, "hide", bottom=True)
        return m
    for x in (-0.95, 0.95):
        for y in (-1.5, 1.5):
            foot = vec(x * 1.25, y, 0.1)
            head = vec(x, 0, PIVOT)
            side = X * 0.09
            along = (head - foot) / 2
            up = np.cross(along, X)
            m.block((foot + head) / 2, side, up / np.linalg.norm(up) * 0.09, along, "beam", bottom=True)
        m.block(vec(x * 1.25, 0, 0.12), X * 0.12, Y * 2.1, Z * 0.12, "beam", bottom=True)
        m.block(vec(x * 1.13, 0, 1.3), X * 0.06, Y * 0.95, Z * 0.07, "beam", bottom=True)
    for y in (-1.9, 1.9):
        m.block(vec(0, y, 0.14), X * 1.35, Y * 0.10, Z * 0.10, "beam", bottom=True)
    pole(m, vec(-1.15, 0, PIVOT), vec(1.15, 0, PIVOT), 0.10, "beam", m.pick(8, 6, 5, 4))
    if m.detail < 3:
        stones(m, m.pick(8, 5, 3, 0), (1.8, 2.8, -1.8, -0.8), 0.22, seed=3)
    return m


# name: (shape, how many). The order is that of `Part` in game_render's castle.rs.
PARTS = {
    "stone_wall": (stone_wall, 15), "stone_corner": (stone_corner, 3), "rubble": (rubble, 12), "ramp": (ramp, 3),
    "parapet": (parapet, 4), "gatehouse": (gatehouse, 8), "tower": (tower, 6), "tenshu": (tenshu, 10), "tenshu_ruin": (tenshu_ruin, 4),
    "barricade": (barricade, 3), "ladder": (ladder, 3), "ram": (ram, 1), "cannon": (cannon, 1), "mangonel": (mangonel, 2),
}
