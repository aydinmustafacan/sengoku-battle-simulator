"""The horse with mane, tail and tack: saddle, saddle cloth, bridle, stirrups.
The animal itself is sculpted in horse_body.py. Faces +y, hooves at z = 0."""
import functools
import math

import numpy as np

import horse_body
from horse_body import BROW, NOSE, TOP, at, smooth
from sculpt import Sculpt
from shapes import Shape, unit, vec
from skeleton import REST, on

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)


@functools.cache
def animal():
    return Sculpt(horse_body.whole(), (0, -1.0, -0.01), (0.34, 1.36, 2.0), 0.006, (13000, 3600, 1300, 330, 110), keep=horse_body.face)


def outside(p, gap):
    """The nearest place `gap` above the horse's skin."""
    clay = animal().clay
    p = np.array(p, float)
    for _ in range(6):
        q = p[None] * (np.sign(p[0]) or 1, 1, 1)
        n = clay.slope(q, 0.004)[0] * (np.sign(p[0]) or 1, 1, 1)
        p = p + n * (gap - float(clay(q)[0]))
    return p


def lock(m, line, wide, thin, face, skin, u=0.0, region="horse_hair"):
    """A lock of hair along points, flat towards `face`, running to a point."""
    last = len(line) - 1
    rings = []
    for k, p in enumerate(line):
        d = unit(line[min(k + 1, last)] - line[max(k - 1, 0)])
        side = unit(np.cross(d, face))
        f = k / last
        w = wide * (0.75 + 0.6 * f - 1.32 * f * f * f)
        rings.append((p, side * w, np.cross(d, side) * thin * (1 - 0.7 * f), 1 - f, skin(p) if callable(skin) else skin))
    start = len(m.points)
    m.loft(rings, region, 3 if region == "mane" else m.pick(4, 3), u0=u, u1=u + 0.24)
    # Lit as one mass, not lock by lock.
    if m.detail < 2:
        for i in range(start, len(m.points)):
            k = min(range(len(rings)), key=lambda k: float(np.sum((rings[k][0] - m.points[i]) ** 2)))
            off = m.points[i] - rings[k][0]
            m.normals[i] = unit(unit(face) + 0.55 * unit(off) if np.linalg.norm(off) > 1e-6 else face)


def crest(t):
    """Where the mane grows, from the withers (0) to between the ears (1)."""
    line = np.array([(0.33, 1.440), (0.45, 1.532), (0.60, 1.664), (0.74, 1.742), (0.85, 1.792), (0.905, 1.785)])
    s = np.linspace(0, 1, len(line))
    return vec(0, np.interp(t, s, line[:, 0]), np.interp(t, s, line[:, 1]))


def tail_skin(p):
    """Down the tail from bone to bone."""
    f = float(np.interp(p[2], (0.62, 0.86, 0.90, 1.14), (2, 1, 1, 0)))
    return on("h_tail", "h_tail2", f) if f <= 1 else on("h_tail2", "h_tail3", f - 1)


def tuck(level):
    """Where a point of the skin goes at a level: inwards under the mane and
    the saddle cloth, or the big triangles of a horse far off would cut through
    them."""
    deep = (0, 0.026, 0.028, 0.035, 0.035)[level]
    if not deep:
        return lambda p: p
    line = np.array([crest(t) for t in np.linspace(0, 0.97, 24)])
    clay = animal().clay

    def place(p):
        mane = smooth(0.20, 0.15, np.linalg.norm((line - p) * (0.8, 1, 1), axis=1).min()) * smooth(0.89, 0.84, p[1])
        cloth = smooth(-0.36, -0.30, p[1]) * smooth(0.30, 0.24, p[1]) * smooth(0.92, 0.98, p[2])
        much = max(mane, cloth) * deep
        return p - clay.slope(p[None] * (np.sign(p[0]) or 1, 1, 1), 0.004)[0] * (np.sign(p[0]) or 1, 1, 1) * much if much > 0 else p

    return place


def loose(p):
    """How freely the hair at a place swings, 0 at the root to 1 at the tip."""
    if p[1] < -0.70:
        return float(np.clip((1.20 - p[2]) / 0.80, 0, 1))
    return float(np.clip(min(np.linalg.norm(p - crest(t)) for t in np.linspace(0, 1, 24)) / 0.26, 0, 1))


def hair(m):
    rng = np.random.default_rng(5)
    if m.detail >= 2:
        grid = [[crest(t) + (vec(0, -0.45, 0.7) * 0.03 if up else vec(0.03, 0.02, -0.10)) for t in m.pick(0, 0, (0, 0.5, 1), (0, 1))] for up in (1, 0)]
        at0 = len(m.points)
        m.sheet(grid, "mane", on("h_neck"), thickness=0.06)
        for i in range(at0, len(m.points)):
            m.skins[i] = horse_body.skin(np.array(m.points[i]))
        tail = [vec(0, -0.80, 1.25), vec(0, -0.93, 1.02), vec(0, -0.93, 0.42)]
        m.loft([(p, X * w, Y * w, k / 2, tail_skin(p)) for k, (p, w) in enumerate(zip(tail, (0.03, 0.085, 0.045)))][::-1], "mane", m.pick(0, 0, 4, 3), caps=(True, True))
        return
    # What lies next to the neck, so that no skin shows between the locks.
    for s, long in ((1, 0.150), (-1, 0.050)):
        cols, rows = m.pick(34, 12), m.pick(5, 2)
        grid = []
        for r in range(rows):
            q, row = r / (rows - 1), []
            for t in np.linspace(0.0, 0.97, cols):
                # Shorter at both ends, and ragged.
                deep = long * (0.45 + 0.55 * math.sin(math.pi * min(t * 1.1 + 0.05, 1))) * (1 + 0.22 * math.sin(t * 61) * q)
                p = crest(t) + vec(s * (0.004 + 0.075 * q), -0.05 * q, 0.004 - deep * q)
                row.append(outside(p, 0.004 + 0.003 * math.sin(q * math.pi)) if r else p)
            grid.append(row)
        start = len(m.points)
        m.sheet(grid if s > 0 else [row[::-1] for row in grid], "mane", on("h_neck"), thickness=0.003)
        for i in range(start, len(m.points)):
            m.skins[i] = horse_body.skin(np.array(m.points[i]))
            m.normals[i] = unit(vec(s, 0, 0.45))
    # The mane falls to the right in overlapping locks, some to the other side.
    count = m.pick(198, 24)
    bold = m.pick(1.0, 2.0)
    for k in range(count):
        t = (k + rng.uniform(-0.4, 0.4)) / count
        root = crest(np.clip(t, 0, 0.93))
        s = 1 if rng.random() < 0.80 else -1
        long = (0.155 + 0.075 * math.sin(math.pi * min(t * 1.15, 1))) * rng.uniform(0.70, 1.45) * (0.6 if s < 0 else 1)
        skin = horse_body.skin(root)
        line = [root - Z * 0.012 - X * s * 0.006]
        for q in m.pick((0.10, 0.40, 0.72, 1.0), (0.25, 1.0)):
            p = root + vec(s * (0.030 + 0.075 * q), -0.10 * q * long / 0.2 + 0.012 * math.sin(k * 2.4 + q * 3), 0.024 * (q < 0.2) - long * q)
            line.append(outside(p, 0.006 + 0.012 * q + rng.uniform(0, 0.007)))
        lock(m, line, 0.0100 * bold * rng.uniform(0.6, 1.3), 0.0030, vec(s, 0, 0.35), skin, rng.uniform(0, 0.75), "mane")
    # The forelock hangs between the eyes.
    for k in range(m.pick(20, 4)):
        a = rng.uniform(-1, 1)
        line = [at(-0.035, 0.050, a * 0.012)] + [at(q * rng.uniform(0.85, 1.1), 0.075 - q * 0.10, a * (0.014 + q * 0.16)) for q in m.pick((0.03, 0.09, 0.17), (0.08, 0.17))]
        line = [line[0]] + [p if i == 0 else outside(p, 0.007) for i, p in enumerate(line[1:])]
        lock(m, line, 0.0095 * bold, 0.003, BROW, on("h_head"), rng.uniform(0, 0.75), "mane")
    # The tail: from the dock down to the hocks.
    dock = vec(0, -0.800, 1.235)
    for k in range(m.pick(120, 18)):
        a, r = rng.uniform(0, math.tau), math.sqrt(rng.random())
        o = vec(math.cos(a), math.sin(a), 0) * r
        end = rng.uniform(0.34, 0.66) if r < 0.7 else rng.uniform(0.42, 0.86)
        line = [dock + vec(o[0] * 0.026, 0.035, o[1] * 0.022)]
        for q in m.pick((0.10, 0.28, 0.50, 0.76, 1.0), (0.12, 0.45, 1.0)):
            swell = math.sin(math.pi * min(0.16 + q * 0.58, 1)) * 0.078
            line.append(vec(o[0] * swell + 0.010 * math.sin(q * 5 + k), -0.835 - 0.105 * math.sin(min(q * 2.6, 1.57)) + 0.02 * q + o[1] * swell * 0.8, 1.245 + (end - 1.245) * q ** 1.15 + 0.012 * (q < 0.2)))
        lock(m, line, 0.0115 * bold, 0.0045, vec(o[0], o[1] - 0.2, 0.01), tail_skin, rng.uniform(0, 0.75), "mane")


def strap(m, line, wide, thick, region, skin, gap=0.004, snug=True):
    """A flat band that lies on the skin along a row of points."""
    clay = animal().clay
    pts = [outside(p, gap) if snug else np.array(p, float) for p in line]
    rings = []
    for k, p in enumerate(pts):
        d = unit(pts[min(k + 1, len(pts) - 1)] - pts[max(k - 1, 0)])
        s = np.sign(p[0]) or 1
        n = clay.slope(p[None] * (s, 1, 1), 0.004)[0] * (s, 1, 1)
        across = unit(np.cross(d, n))
        rings.append((p, across * wide, np.cross(d, across) * thick, k / (len(pts) - 1), skin(p) if callable(skin) else skin))
    m.loft(rings, region, m.pick(6, 4), caps=(True, True))
    return pts


def dense(points, n):
    """n points along a smooth curve through the given ones."""
    p = np.array(points, float)
    q = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    out = []
    for t in np.linspace(0, len(p) - 1, n):
        i = min(int(t), len(p) - 2)
        f = t - i
        a, b, c, d = q[i], q[i + 1], q[i + 2], q[i + 3]
        out.append(0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f * f + (3 * b - a - 3 * c + d) * f**3))
    return out


def tassel(m, p, long, skin):
    """A tuft of dyed cord."""
    m.tube(p, p - Z * 0.022, 0.0085, 0.0100, "cord", 5, skin)
    m.loft([(p - Z * z, X * r, Y * r, 1 - k / 3, skin) for k, (z, r) in enumerate(((0.018, 0.008), (0.040, 0.0165), (long * 0.75, 0.0190), (long, 0.0150)))][::-1], "cord", m.pick(7, 4), caps=(True, False))


def tack(m):
    body = on("h_body")
    # Saddle cloth, hugging the barrel, with a rolled hem.
    cols, rows = m.pick(23, 11, 5, 4), m.pick(9, 4, 2, 2)
    grid = []
    for r in range(rows):
        y = -0.33 + 0.60 * r / (rows - 1)
        line = []
        for a in np.linspace(1.86, -1.86, cols):
            p = vec(math.sin(a) * 0.30, y + 0.012 * math.sin(a * 9) * (abs(a) > 1.2), 1.045 + math.cos(a) * 0.32)
            drop = max(0.0, abs(a) - 1.35)
            line.append(outside(p, 0.012 + 0.020 * drop + (0.006 * math.sin(y * 34 + a * 3) * drop if m.detail == 0 else 0)) if m.detail < 3 else p)
        grid.append(line)
    m.sheet(grid, "coat", body, thickness=0.012)
    if m.detail >= 2:
        return
    # Leather flaps under the rider's legs.
    for s in (1, -1):
        flap = []
        for r in range(m.pick(7, 3)):
            f = r / (m.pick(7, 3) - 1)
            row = []
            for q in np.linspace(-1, 1, m.pick(6, 3)):
                half = 0.150 + 0.045 * math.sin(math.pi * min(f * 1.1, 1))
                a = 0.42 + 1.22 * f
                row.append(outside(vec(s * math.sin(a) * 0.30, -0.02 + s * q * half * (1 - 0.35 * max(0, f - 0.7) / 0.3), 1.05 + math.cos(a) * 0.33), 0.030))
            flap.append(row)
        m.sheet(flap, "leather", body, thickness=0.010)
    # The saddle: a dished seat between two arches of lacquered wood.
    seat = []
    for y in np.linspace(-0.235, 0.185, m.pick(9, 4)):
        f = (y + 0.025) / 0.21
        row = []
        for x in np.linspace(-1, 1, m.pick(9, 5)):
            row.append(vec(x * 0.150, y, 1.392 + 0.040 * f * f - 0.075 * x * x + 0.012 * math.cos(x * 3)))
        seat.append(row)
    m.sheet(seat, "leather", body, thickness=0.022)
    for y, lean, h, w in ((0.185, 0.030, 0.105, 0.155), (-0.235, -0.045, 0.085, 0.165)):
        # Arch: outer and inner curve, joined.
        steps = m.pick(18, 8)
        rings = []
        for k in range(steps + 1):
            a = math.pi * (-0.13 + 1.26 * k / steps)
            r = 1 + 0.05 * math.cos(2 * a)
            c = vec(math.cos(a) * w * 0.93 * r, y + lean * max(math.sin(a), 0), 1.335 + math.sin(a) * (h + 0.030) * r)
            out = unit(vec(math.cos(a) / w, 0, math.sin(a) / h))
            thick = 0.026 + 0.016 * max(math.sin(a), 0)
            rings.append((c, out * thick, Y * 0.0135, k / steps, body))
        m.loft(rings, "scabbard", m.pick(8, 5), caps=(True, True))
        if m.detail == 0:
            edge = [(c + ax * 1.02, unit(ax) * 0.0045, Y * 0.0155, v, s) for c, ax, _, v, s in rings]
            m.loft(edge, "gold", 6, caps=(True, True))
    # Girth.
    around = [vec(math.sin(a) * 0.30, 0.10, 1.045 - math.cos(a) * 0.33) for a in np.linspace(-1.5, 1.5, m.pick(15, 7))]
    strap(m, around, 0.026, 0.005, "cord", body, 0.006)
    # Breast strap and crupper with tufts, in the clan's colour.
    n = m.pick(19, 9)
    breast = dense([(0.27, 0.16, 1.18), (0.235, 0.40, 1.12), (0.150, 0.63, 1.075), (0.0, 0.69, 1.060), (-0.150, 0.63, 1.075), (-0.235, 0.40, 1.12), (-0.27, 0.16, 1.18)], n)
    rump = dense([(0.25, -0.26, 1.20), (0.235, -0.52, 1.15), (0.150, -0.76, 1.125), (0.0, -0.84, 1.15), (-0.150, -0.76, 1.125), (-0.235, -0.52, 1.15), (-0.25, -0.26, 1.20)], n)
    for line, big in ((breast, 1.0), (rump, 0.9)):
        pts = strap(m, line, 0.0125, 0.006, "cord", body, 0.007)
        for k in range(1, len(pts) - 1, m.pick(2, 2)):
            tassel(m, pts[k] + vec(0, 0, -0.006) + unit(vec(pts[k][0], pts[k][1] * 0.5, 0)) * 0.012, 0.115 * big, body)
    bridle(m)
    for s, side in ((1, "r"), (-1, "l")):
        stirrup(m, s, on("foot_" + side))


def bridle(m):
    head = on("h_head")
    n = m.pick(17, 7)
    if m.detail < 2:
        # Over the nose, and behind the ears down to the bit.
        for t, z in ((0.330, 0.0),):
            loop = [at(t, 0.075 * math.cos(a) - 0.035, 0.075 * math.sin(a)) for a in np.linspace(-math.pi, math.pi, n)]
            strap(m, loop, 0.0085, 0.0030, "cord", head, 0.003)
        for s in (1, -1):
            cheek = dense([at(-0.022, 0.050, 0), at(0.020, -0.010, s * 0.070), at(0.180, -0.040, s * 0.075), at(0.330, -0.040, s * 0.052), at(0.432, -0.046, s * 0.045)], m.pick(12, 5))
            strap(m, cheek, 0.0080, 0.0030, "cord", head, 0.003)
            if m.detail == 0:
                front = dense([at(0.030, -0.010, s * 0.072), at(0.050, 0.045, s * 0.045), at(0.058, 0.062, 0)], 6)
                strap(m, front, 0.0075, 0.0030, "cord", head, 0.003)
                # Bit: a ring and its cheek piece.
                c = outside(at(0.440, -0.050, s * 0.046), 0.008)
                ring = [c + (NOSE * math.cos(a) + BROW * math.sin(a)) * 0.021 for a in np.linspace(0, math.tau, 11)]
                m.loft([(p, X * 0.0030, unit(p - c) * 0.0030, k / 10, head) for k, p in enumerate(ring)], "iron", 5)
                tassel(m, outside(at(0.150, -0.075, s * 0.078), 0.012), 0.10, head)
    # Reins, from the bit to the rider's left hand.
    for s in (1, -1):
        bit, hand = at(0.440, -0.050, s * 0.056), vec(-0.03 + s * 0.02, 0.34, 1.56)
        line = dense([bit, (bit * 0.62 + hand * 0.38) + vec(s * 0.055, 0, -0.085), hand], m.pick(8, 4, 3, 3))
        rings = []
        for k, p in enumerate(line):
            f = k / (len(line) - 1)
            d = unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)])
            side = unit(np.cross(d, X))
            rings.append((p, side * 0.0095, np.cross(d, side) * 0.0025, f, head if f < 0.05 else body_hand(f)))
        m.loft(rings, "cord", 4)


def body_hand(f):
    return on("h_neck", "h_body", float(np.clip((f - 0.2) / 0.8, 0, 1)))


def stirrup(m, s, skin):
    """Abumi: an open slipper of lacquered iron that holds the whole foot."""
    f = REST["foot_r"] * vec(s, 1, 0)
    n = m.pick(11, 5)
    sole = [(-0.105, 0.030), (-0.05, 0.046), (0.05, 0.054), (0.13, 0.055), (0.185, 0.046), (0.205, 0.030)]
    keep = m.pick(range(6), (0, 2, 4, 5))
    m.loft([(f + vec(0, y, -0.012 + 0.05 * max(0, (y - 0.13) / 0.08) ** 2), -X * w, Z * 0.009, k / 5, skin) for k, (y, w) in enumerate(sole) if k in keep], "scabbard", m.pick(8, 5), caps=(True, True))
    # The toe curls up and back over the instep.
    curl = [(0.190, 0.000, 0.046), (0.225, 0.040, 0.046), (0.222, 0.090, 0.044), (0.180, 0.125, 0.038), (0.140, 0.132, 0.026)]
    m.sheet([[f + vec(x * w * 1.05, y - 0.030 * x * x, z) for x in np.linspace(-1, 1, m.pick(7, 3))] for y, z, w in (curl if m.detail == 0 else curl[::2])], "scabbard", skin, thickness=0.010)
    if m.detail == 0:
        m.box(f + vec(0, 0.150, 0.150), X * 0.014, Y * 0.004, Z * 0.026, "gold", skin)
        m.tube(f + vec(0, 0.150, 0.170), f + vec(0, 0.075, 0.42), 0.0075, 0.0075, "leather", 5, skin, caps=(False, False))


@functools.cache
def _dressed(level):
    m = Shape(level)
    animal().into(m, level, "horse", horse_body.skin, tuck(level))
    hair(m)
    tack(m)
    return m


def horse(m):
    """All riders' horses are the same; only the game colours them."""
    m.join(_dressed(m.level))
