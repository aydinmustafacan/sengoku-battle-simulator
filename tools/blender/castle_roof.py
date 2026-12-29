"""Roofs of castles: hollow slopes of tiles with turned-up corners, ridges,
gables and what sits on them. Outside is up; z is up. `m` is a castle.Plant."""
import math

import numpy as np

from buildings import X, Y
from castle_paint import BANDS, LAYERS, METRES
from castle_wear import bones, gone, tear
from nature import SEEN, SEEN_AND_SHADOW, Z
from shapes import unit, vec

SIDES = (((1, 1), (-1, 1)), ((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((-1, 1), (-1, -1)))


def quad(m, points, uvs, layer, out, shade=(1.0,) * 4, normals=None, passes=SEEN_AND_SHADOW):
    """Four corners seen from `out`, whichever way round they are given. `uvs`
    in repeats of the layer, v down."""
    left = tear(m, points, uvs, shade, normals or [out] * 4)
    if left is not None:
        m.whole = True
        for _, p, at, dark, ns in left:
            quad(m, p, at, layer, out, dark, normals and ns, passes)
        m.whole = False
        return
    flat = np.cross(points[2] - points[0], points[3] - points[1])
    if np.linalg.norm(flat) < 1e-9:
        return
    flat = unit(flat)
    order = (0, 1, 2, 3)
    if np.dot(flat, out) < 0:
        flat, order = -flat, (3, 2, 1, 0)
    face = []
    for k in order:
        n = flat if normals is None else normals[k]
        face.append(m.vertex(points[k], n, (0, 0), passes + 4 * (LAYERS.index(layer) + 1), 0, shade[k], 0))
        m.uvs[-1] = (uvs[k][0], 1 - uvs[k][1])
    m.faces.append(tuple(face))


def trim(m, a, b, c, d, band, out, along=None, shade=(0.9, 0.9), passes=SEEN_AND_SHADOW, normals=None):
    """A strip of one band of the trim: a, b are its lower edge, d, c the upper
    one. `along`: metres at a and b, if not how far they are along x or y."""
    top = BANDS.index(band)
    # Clear of the neighbours, which shine through from afar.
    v0, v1 = (top + 0.95) / len(BANDS), (top + 0.05) / len(BANDS)
    if along is None:
        k = X if abs(np.dot(b - a, X)) >= abs(np.dot(b - a, Y)) else Y
        ends = [np.dot(p, k) for p in (a, b, c, d)]
    else:
        ends = [along[0], along[1], along[1], along[0]]
    us = [e / METRES["trim"] for e in ends]
    quad(m, [a, b, c, d], [(us[0], v0), (us[1], v0), (us[2], v1), (us[3], v1)], "trim", out, (shade[0], shade[0], shade[1], shade[1]), normals, passes)


def sweep(m, line, half, high, end=True):
    """A ridge of stacked tiles along a row of points, a round row on top.
    `end`: a demon's face, onigawara, closes its last point."""
    line = [np.asarray(p, float) for p in line]
    gone = 0.0
    rows = []
    for k, p in enumerate(line):
        d = unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)])
        side = unit(np.cross(d, Z))
        gone += np.linalg.norm(p - line[k - 1]) if k else 0.0
        rows.append((p, side, gone))
    for (p, s, u), (q, t, w) in zip(rows, rows[1:]):
        for k in (1, -1):
            trim(m, p + s * half * k - Z * 0.12, q + t * half * k - Z * 0.12, q + t * half * k * 0.8 + Z * high, p + s * half * k * 0.8 + Z * high, "ridge", s * k + Z * 0.1, (u, w), (0.8, 0.95))
            if m.detail < 2:
                trim(m, p + s * half * k * 0.95 + Z * high, q + t * half * k * 0.95 + Z * high, q + Z * (high + half * 0.7), p + Z * (high + half * 0.7), "cap", s * k + Z, (u, w), (0.9, 1.0))
        if m.detail >= 2:
            trim(m, p + s * half * 0.8 + Z * high, q + t * half * 0.8 + Z * high, q - t * half * 0.8 + Z * high, p - s * half * 0.8 + Z * high, "cap", Z, (u, w), (1.0, 1.0))
    p, s, _ = rows[-1]
    d = unit((line[-1] - line[-2]) * vec(1, 1, 0))
    if m.detail < 2 and end:
        m.block(p + Z * (high * 0.5 - 0.02) + d * 0.02, s * half * 1.35, d * 0.07, Z * (high * 0.5 + half * 0.55), "stone", shade=(0.42, 0.55), bottom=True)
        # Its brow.
        m.block(p + Z * (high + half * 0.75) + d * 0.02, s * half * 0.7, d * 0.06, Z * half * 0.35, "stone", shade=(0.45, 0.55))
    else:
        trim(m, p + s * half - Z * 0.12, p - s * half - Z * 0.12, p - s * half * 0.8 + Z * high, p + s * half * 0.8 + Z * high, "ridge", d, (0, 2 * half))


def skirt(m, low, z, top, z1, wall, at=vec(0, 0, 0), curl=0.55, sag=0.32, hips=True):
    """Four slopes from half sizes `low` at height z to `top` at z1. `wall`: half
    sizes of the walls below, and the height they end at."""
    n, rows = m.pick(8, 6, 4, 2), m.pick(4, 3, 2, 1)
    lift = lambda t: curl * abs(2 * t - 1) ** 3.5
    rise = lambda f: f * (1 - sag) + sag * f * f
    size = lambda f: (low[0] + (top[0] - low[0]) * f, low[1] + (top[1] - low[1]) * f)
    # Closer together near the corners, where it bends.
    steps = [0.5 - 0.5 * math.copysign(abs(1 - 2 * k / n) ** 0.7, 1 - 2 * k / n) for k in range(n + 1)]
    steps = [0.0 if k == 0 else 1.0 if k == n else t for k, t in enumerate(steps)]

    def corner(q, f, up=0.0):
        w, d = size(f)
        return at + vec(q[0] * w, q[1] * d, z + (z1 - z) * rise(f) + curl * (1 - f) ** 2 + up)

    for a, b in SIDES:
        out = unit(vec(a[0] + b[0], a[1] + b[1], 0))
        k = X if a[1] == b[1] else Y
        def surf(t, f):
            w, d = size(f)
            q = vec(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, 0)
            return at + vec(q[0] * w, q[1] * d, z + (z1 - z) * rise(f) + lift(t) * (1 - f) ** 2)
        def normal(t, f):
            e = 1e-3
            c = np.cross(surf(min(t + e, 1), f) - surf(max(t - e, 0), f), surf(t, min(f + e, 1)) - surf(t, max(f - e, 0)))
            return unit(c if c[2] > 0 else -c)
        long = [0.0]
        for r in range(rows):
            long.append(long[-1] + np.linalg.norm(surf(0.5, (r + 1) / rows) - surf(0.5, r / rows)))
        repeat = METRES["tiles"]
        bones(m, surf, 2 * low[0] if k is X else 2 * low[1], len(m.points))
        for t0, t1 in zip(steps, steps[1:]):
            for r in range(rows):
                spots = [(t0, r), (t1, r), (t1, r + 1), (t0, r + 1)]
                p = [surf(t, f / rows) for t, f in spots]
                uvs = [(np.dot(q, k) / repeat, -long[f] / repeat) for q, (_, f) in zip(p, spots)]
                shade = [0.92 + 0.08 * (1 - f / rows) if wall else 0.95 for _, f in spots]
                quad(m, p, uvs, "tiles", out + Z, shade, [normal(t, f / rows) for t, f in spots])
            # The edge: the ends of the tiles, a plastered board set back under
            # them, and the rafters from there to the wall.
            e0, e1 = surf(t0, 0), surf(t1, 0)
            trim(m, e0 - Z * 0.24, e1 - Z * 0.24, e1, e0, "eave", out, shade=(0.8, 0.95))
            if m.detail > 2:
                continue
            inset = lambda t, by: (at + (surf(t, 0) - at) * vec(1 - by / low[0], 1 - by / low[1], 1))
            i0, i1 = inset(t0, 0.16), inset(t1, 0.16)
            if m.detail < 2:
                m.panel(*(([i0 - Z * 0.42, i1 - Z * 0.42, i1 - Z * 0.16, i0 - Z * 0.16])), "white", shade=(0.62, 0.55), normal=out)
                trim(m, i1 - Z * 0.24, i0 - Z * 0.24, e0 - Z * 0.24, e1 - Z * 0.24, "barge", -Z, shade=(0.4, 0.4), passes=SEEN)
            g = lambda t: at + vec((a[0] + (b[0] - a[0]) * t) * wall[0], (a[1] + (b[1] - a[1]) * t) * wall[1], wall[2])
            trim(m, g(t0), g(t1), i1 - Z * 0.42, i0 - Z * 0.42, "rafters", -Z, shade=(0.45, 0.7), passes=SEEN)
    if hips and m.detail < 3:
        k = m.pick(5, 4, 2)
        for x in (1, -1):
            for y in (1, -1):
                sweep(m, [corner((x, y), 1 - 0.90 * i / k) for i in range(k + 1)], 0.15, m.pick(0.26, 0.26, 0.22))


def straight(sag=0.22):
    """How a gable's edge rises from its foot (0) to its ridge (1)."""
    return lambda f: f * (1 - sag) + sag * f * f


def wavy(f):
    """Of a kara-hafu: hollow at the foot, round at the top."""
    return 0.5 - 0.5 * math.cos(math.pi * f ** 0.92)


def gable(m, c, out, half, high, deep, rise=None, face="white", over=0.45, board=0.34, end=True, cap=0.17, pendant="gilt", rows=None):
    """A gable that looks along `out`: `c` is the middle of its foot, below the
    edge of its roof, which goes `deep` back from there."""
    rise = rise or straight()
    side = np.cross(out, Z)
    n = rows or m.pick(5, 4, 2, 1)
    repeat = METRES["tiles"]
    at = lambda f, s, back=0.0: c + side * s * half * (1 - f) + Z * high * rise(f) - out * back
    long = [0.0]
    for r in range(n):
        long.append(long[-1] + np.linalg.norm(at((r + 1) / n, 1) - at(r / n, 1)))
    for s in (1, -1):
        def normal(f):
            e = 1e-3
            d = at(min(f + e, 1), s) - at(max(f - e, 0), s)
            q = np.cross(d, out)
            return unit(q if q[2] > 0 else -q)
        bones(m, lambda t, f: at(f, s, deep * t), deep, len(m.points))
        for r in range(n):
            f0, f1 = r / n, (r + 1) / n
            p = [at(f0, s), at(f0, s, deep), at(f1, s, deep), at(f1, s)]
            uvs = [(np.dot(q, out) / repeat, -long[r + (k > 1)] / repeat) for k, q in enumerate(p)]
            quad(m, p, uvs, "tiles", Z + side * s * 0.1, (0.95,) * 4, [normal(f0), normal(f0), normal(f1), normal(f1)])
            # The board along the edge, and the wall set back behind it.
            if m.detail < 3:
                trim(m, at(f0, s) - Z * (board + 0.10), at(f1, s) - Z * (board + 0.10), at(f1, s) - Z * 0.10, at(f0, s) - Z * 0.10, "barge", out, (long[r], long[r + 1]), (0.85, 0.75))
                trim(m, at(f0, s, -0.03) - Z * 0.12, at(f1, s, -0.03) - Z * 0.12, at(f1, s, -0.03) + Z * 0.05, at(f0, s, -0.03) + Z * 0.05, "eave", out, (long[r], long[r + 1]), (0.8, 0.95))
            if m.detail < 2:
                trim(m, at(f0, s, over) - Z * 0.12, at(f1, s, over) - Z * 0.12, at(f1, s) - Z * (board + 0.10), at(f0, s) - Z * (board + 0.10), "barge", -Z - side * s * 0.2, (long[r], long[r + 1]), (0.4, 0.5), passes=SEEN)
            w0, w1 = at(f0, s, over), at(f1, s, over)
            foot = lambda p: vec(p[0], p[1], c[2] - 0.25)
            if face == "white":
                m.panel(*((foot(w0), foot(w1), w1, w0) if s > 0 else (foot(w1), foot(w0), w0, w1)), "white", shade=(0.8, 0.58), normal=out)
            else:
                u = [np.dot(p, side) / METRES["trim"] for p in (w0, w1)]
                v = [(BANDS.index(face) + 0.95 - 0.9 * min(max((p[2] - c[2] + 0.25) / (high + 0.25), 0), 1)) / len(BANDS) for p in (foot(w0), foot(w1), w1, w0)]
                quad(m, [foot(w0), foot(w1), w1, w0], [(u[0], v[0]), (u[1], v[1]), (u[1], v[2]), (u[0], v[3])], "trim", out, (0.85, 0.85, 0.6, 0.6))
    if m.detail < 2 and pendant:
        # The gegyo hangs from the point where the boards meet.
        k = min(high * 0.13, 0.27)
        p = at(1, 1) - Z * (board + k * 0.9) + out * 0.05
        m.block(p, unit(side + Z) * k * 0.62, unit(side - Z) * k * 0.62, out * 0.05, pendant, shade=(0.55, 0.75))
    if m.detail < 3 and cap:
        sweep(m, [at(1, 1, deep), at(1, 1, 0.06)], cap, cap * 1.7, end)


def hip_and_gable(m, low, z, top, z1, ridge, wall, at=vec(0, 0, 0), over=0.5, finial=None, face="lattice", curl=0.55):
    """An irimoya: slopes all round up to half sizes `top` at z1, and from there
    a gabled roof with its ridge along x."""
    skirt(m, low, z, top, z1, wall, at, curl)
    for s in (1, -1):
        gable(m, at + vec(s * (top[0] + over), 0, z1 - 0.02), X * s, top[1] + 0.04, ridge - z1, top[0] + over, straight(0.14), face, over, end=False, cap=0)
        if m.detail < 3:
            # Ridges down along the gable's edges.
            k = m.pick(3, 2, 1)
            f = lambda q: q * 0.86 + 0.14 * q * q
            for y in (1, -1):
                sweep(m, [at + vec(s * (top[0] + over - 0.32), y * top[1] * (1 - q), z1 + (ridge - z1) * f(q)) for q in [1 - 0.95 * i / k for i in range(k + 1)]], 0.13, 0.20)
    # The great ridge, a little higher at its ends.
    long, n = top[0] + over + 0.05, m.pick(4, 3, 2, 1)
    tall = 0.42
    for s in (1, -1):
        sweep(m, [at + vec(s * long * i / n, 0, ridge + 0.18 * (i / n) ** 2) for i in range(n + 1)], 0.20, tall)
        if finial:
            dolphin(m, at + vec(s * (long - 0.55), 0, ridge + tall + 0.24), X * s, finial[1], finial[0])


def dolphin(m, c, out, size, region):
    """A shachihoko: it bites the ridge, and its tail stands up at the end."""
    if gone(m, c):
        return
    if m.detail > 2:
        m.block(c + Z * size * 0.55 + out * 0.1 * size, out * 0.16 * size, np.cross(out, Z) * 0.12 * size, Z * size * 0.55, region, shade=(0.8, 1.0))
        return
    side = np.cross(out, Z)
    line = [(-0.42, 0.10), (-0.22, 0.20), (0.02, 0.24), (0.24, 0.42), (0.28, 0.72), (0.16, 0.98), (0.02, 1.16)]
    radii = [0.13, 0.20, 0.21, 0.17, 0.12, 0.075, 0.03]
    if m.detail == 2:
        line, radii = line[1::2], radii[1::2]
    m.limb([c + (out * x + Z * y) * size for x, y in line], [r * size for r in radii], region, m.pick(8, 6, 4), SEEN_AND_SHADOW, sway=(0, 0), shade=(0.75, 1.0))

    def fin(*p):
        p = [c + (out * x + Z * y + side * w) * size for x, y, w in p]
        m.panel(*p, region, shade=(0.75, 1.0))
        m.panel(*p[::-1], region, shade=(1.0, 0.75))

    # The tail's two lobes, the fin along the back, one on either side.
    fin((0.10, 1.02, 0), (0.02, 1.02, 0), (-0.30, 1.42, 0), (-0.04, 1.36, 0))
    fin((0.16, 0.98, 0), (0.06, 1.04, 0), (0.12, 1.42, 0), (0.38, 1.34, 0))
    if m.detail < 2:
        fin((0.36, 0.34, 0), (0.36, 0.76, 0), (0.56, 0.78, 0), (0.56, 0.46, 0))
        for s in (1, -1):
            fin((0.02, 0.30, s * 0.16), (0.16, 0.42, s * 0.16), (0.10, 0.62, s * 0.40), (-0.12, 0.46, s * 0.42))


def quoins(m, edge, x, y, courses, seed=0, proud=0.05, long=(1.25, 0.62)):
    """The long and short stones by turns that hold a corner together. They lie
    in the two faces, so that the edge stays straight. `edge(f)`: the corner from
    its foot (0) to its top (1); x, y: which way is out."""
    rng = np.random.default_rng(900 + seed)
    push = vec(x, y, 0) * proud
    if m.detail > 2:
        courses = 1
    for i in range(courses):
        joint = 0.055 if m.detail < 2 else 0.0
        a, b = edge((i + joint) / courses) + push, edge((i + 1 - joint) / courses) + push
        light = rng.uniform(0.22, 1.0)
        for k, (into, out) in enumerate(((X * -x, Y * y), (Y * -y, X * x))):
            reach = into * (long[(i + k) % 2] if courses > 1 else sum(long) / 2) * rng.uniform(0.9, 1.1)
            p = [a, a + reach, b + reach, b]
            size = METRES["stone"]
            tall = np.linalg.norm(b - a) / size
            shift = rng.uniform()
            uvs = [(shift, tall), (shift + np.linalg.norm(reach) / size, tall), (shift + np.linalg.norm(reach) / size, 0), (shift, 0)]
            quad(m, p, uvs, "stone", out + Z * 0.3, (light * 0.94, light * 0.94, light, light))
            if m.detail < 2:
                # Its other edges, down to the wall behind.
                back = -out * (proud + 0.06)
                for q, r, way in ((p[1], p[2], into), (p[3], p[2], Z), (p[0], p[1], -Z)):
                    quad(m, [q, r, r + back, q + back], [(0, 0), (tall, 0), (tall, 0.05), (0, 0.05)], "stone", way, (light * 0.7,) * 4, passes=SEEN)


def balcony(m, w, d, z, out=0.75, at=vec(0, 0, 0)):
    """A walk around a storey, with a rail of black lacquer."""
    W, D = w + out, d + out
    m.block(at + Z * z, X * W, Y * D, Z * 0.07, "planks", shade=(0.55, 0.8), bottom=True)
    if m.detail > 2:
        return
    for a, b in SIDES:
        p, q = at + vec(a[0] * W * 0.985, a[1] * D * 0.985, z), at + vec(b[0] * W * 0.985, b[1] * D * 0.985, z)
        face = unit(vec(a[0] + b[0], a[1] + b[1], 0))
        long = np.linalg.norm(q - p)
        for up, thick in ((0.80, 0.055), (0.42, 0.035)) if m.detail < 2 else ((0.80, 0.07),):
            for s in (1, -1):
                trim(m, p + Z * (up - thick) + face * s * thick, q + Z * (up - thick) + face * s * thick, q + Z * (up + thick) + face * s * thick, p + Z * (up + thick) + face * s * thick, "lacquer", face * s, passes=SEEN)
            trim(m, p + Z * (up + thick) + face * thick, q + Z * (up + thick) + face * thick, q + Z * (up + thick) - face * thick, p + Z * (up + thick) - face * thick, "lacquer", Z)
        n = max(2, round(long / m.pick(1.3, 2.0, 4.0)))
        for k in range(n):
            c = p + (q - p) * k / n
            m.block(c + Z * 0.45, X * 0.05, Y * 0.05, Z * 0.45, "beam", shade=(0.25, 0.32))
            if k == 0 and m.detail < 2:
                m.block(c + Z * 0.98, X * 0.07, Y * 0.07, Z * 0.09, "gilt", shade=(0.8, 1.0))
