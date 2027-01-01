"""The horse with mane, tail and tack: saddle, saddle cloth, bridle, stirrups.
The animal itself is sculpted in horse_body.py. Faces +y, hooves at z = 0."""
import functools
import math

import numpy as np

import horse_body
from atlas import REGIONS, W
from horse_body import BROW, NOSE, TOP, at, smooth
from sculpt import Sculpt
from shapes import Shape, unit, vec
from skeleton import REST, on

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)
# Where the straps round breast and rump run, before they are laid on the skin.
BREAST = [(0.27, 0.16, 1.18), (0.235, 0.40, 1.12), (0.150, 0.63, 1.075), (0.0, 0.69, 1.060), (-0.150, 0.63, 1.075), (-0.235, 0.40, 1.12), (-0.27, 0.16, 1.18)]
RUMP = [(0.25, -0.26, 1.20), (0.235, -0.52, 1.15), (0.150, -0.76, 1.125), (0.0, -0.84, 1.15), (-0.150, -0.76, 1.125), (-0.235, -0.52, 1.15), (-0.25, -0.26, 1.20)]


@functools.cache
def animal():
    return Sculpt(horse_body.whole(), (0, -1.0, -0.01), (0.34, 1.36, 2.0), 0.006, (13000, 3600, 1260, 316, 110), keep=horse_body.face)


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
    """Where a point of the skin goes at a level: inwards under the mane,
    the saddle cloth and the straps, or the big triangles of a horse far off would cut through
    them."""
    deep = (0, 0.026, 0.028, 0.035, 0.035)[level]
    if not deep:
        return lambda p: p
    line = np.array([crest(t) for t in np.linspace(0, 0.97, 24)])
    clay = animal().clay
    straps = np.array([outside(q, 0) for way in (BREAST, RUMP) for q in dense(way, 40)])

    def place(p):
        mane = smooth(0.20, 0.15, np.linalg.norm((line - p) * (0.8, 1, 1), axis=1).min()) * smooth(0.89, 0.84, p[1])
        cloth = smooth(-0.36, -0.30, p[1]) * smooth(0.30, 0.24, p[1]) * smooth(0.92, 0.98, p[2])
        strap = 0.8 * smooth(0.10, 0.05, np.linalg.norm(straps - p, axis=1).min())
        much = max(mane, cloth, strap) * deep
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
        m.loft([(p, X * w, Y * w, k / 2, tail_skin(p)) for k, (p, w) in enumerate(zip(tail, (0.03, 0.066, 0.030)))][::-1], "mane", m.pick(0, 0, 4, 3), caps=(True, True))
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
                # Over the crest the two sides meet, clear of the skin.
                row.append(outside(p, m.pick(0.004, 0.014) + 0.003 * math.sin(q * math.pi)) if r else outside(crest(t) + X * s * 0.001, m.pick(0.007, 0.014)) * (0, 1, 1))
            grid.append(row)
        start = len(m.points)
        m.sheet(grid if s > 0 else [row[::-1] for row in grid], "mane", on("h_neck"), thickness=0.003)
        for i in range(start, len(m.points)):
            m.skins[i] = horse_body.skin(np.array(m.points[i]))
            m.normals[i] = unit(vec(s, 0, 0.45))
    # The mane falls to the right in tufts, some to the other side. The locks of
    # a tuft are as long as each other, more or less, bend alike and come
    # together towards the tip.
    bold = m.pick(1.18, 2.0)
    ends = np.cumsum(rng.uniform(0.5, 1.6, m.pick(25, 8)))
    ends = np.concatenate([[0], ends / ends[-1]])
    each = m.pick(6, 3)
    for k, (a, b) in enumerate(zip(ends, ends[1:])):
        mid, half = (a + b) / 2, (b - a) / 2
        s = 1 if k % 5 != 3 else -1
        long = (0.165 + 0.080 * math.sin(math.pi * min(mid * 1.15, 1))) * rng.uniform(0.75, 1.30) * (0.55 if s < 0 else 1)
        back, curl, close = rng.uniform(0.02, 0.20), rng.uniform(-0.022, 0.022), rng.uniform(0.45, 0.85)
        for i in range(each):
            c = (2 * i + 1) / each - 1 + rng.uniform(-0.15, 0.15)
            root = crest(np.clip(mid + c * half * 1.15, 0, 0.95))
            heart = crest(np.clip(mid, 0, 0.95))
            own = long * rng.uniform(0.82, 1.08) * (1 - 0.18 * abs(c))
            # From the far side of the crest, over it and down.
            line = [outside(root - X * s * 0.014, 0.006)]
            over = rng.uniform(0.07, 0.19)
            for q in m.pick((over, 0.27 + over, 0.70, 1.0), (0.22, 1.0)):
                top = root + (heart - root) * close * q
                p = top + vec(s * (0.026 + 0.075 * q), -back * own * q / 0.2 * 0.5 + curl * math.sin(q * 3.0), 0.030 * (q < 0.2) - own * q)
                # The middle of a tuft stands out from its sides.
                line.append(outside(p, 0.006 + 0.010 * q + 0.008 * (1 - c * c) * q + rng.uniform(0, 0.003)))
            # Round like the tuft, so that light picks it out as one.
            face = unit(vec(s, 0.75 * c, 0.35))
            lock(m, line, 0.0105 * bold * rng.uniform(0.7, 1.35), 0.0034, face, horse_body.skin(root), rng.uniform(0, 0.75), "mane")
    # The forelock hangs between the eyes.
    for k in range(m.pick(20, 4)):
        tuft = (k % 3 - 1) * 0.62
        a = tuft + rng.uniform(-0.33, 0.33)
        end = (0.20, 0.235, 0.18)[k % 3] * rng.uniform(0.88, 1.08)
        line = [at(-0.035, 0.050, a * 0.014)]
        for f in m.pick((0.16, 0.50, 1.0), (0.45, 1.0)):
            q = f * end
            line.append(at(q, 0.075 - q * 0.10, (a + (tuft - a) * 0.7 * f) * (0.016 + q * 0.17)))
        line = line[:2] + [outside(p, 0.007 + 0.004 * rng.random()) for p in line[2:]]
        lock(m, line, 0.0105 * bold, 0.003, BROW, on("h_head"), rng.uniform(0, 0.75), "mane")
    # The tail: from the dock down to the hocks.
    dock = vec(0, -0.800, 1.235)
    for k in range(m.pick(90, 18)):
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
    # With few points it would cut through what is round.
    gap += 0 if m.detail == 0 else 0.010 if skin == on("h_head") else 0.016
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


def ribbon(m, rows, region, skin):
    """Pairs of points joined to a strip that is seen from outside only."""
    last = len(rows) - 1
    a = [[m.vertex(p, m.uv(region, k / last, q), skin) for q, p in enumerate(row)] for k, row in enumerate(rows)]
    for (p, q), (r, s), points, after in zip(a, a[1:], rows, rows[1:]):
        middle = (points[0] + after[1]) / 2 - vec(0, (points[0] + after[1])[1] / 2 * 0.8, 1.05)
        out = np.dot(np.cross(points[1] - points[0], after[0] - points[0]), middle) > 0
        m.faces.append((p, q, s, r) if out else (r, s, q, p))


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
    """A tuft of dyed cord, that swings."""
    m.hang = lambda q: 0.55 * (p[2] - q[2] - 0.02) / long
    m.tube(p, p - Z * 0.022, 0.0085, 0.0100, "cord", 5, skin)
    m.loft([(p - Z * z, X * r, Y * r, 1 - k / 3, skin) for k, (z, r) in enumerate(((0.018, 0.008), (0.040, 0.0165), (long * 0.75, 0.0190), (long, 0.0150)))][::-1], "cord", m.pick(7, 4), caps=(True, False))
    m.hang = None


def fringe(m, line, long):
    """Atsubusa: cords hanging side by side from a strap, on the horses of men
    of rank. They go along with the skin behind them, or the shoulders would
    come through at a gallop."""
    n = m.pick(46, 16)
    top = dense(line, n + 1)
    for k, (p, q) in enumerate(zip(top, top[1:])):
        out = unit(vec(p[0] + q[0], (p[1] + q[1]) * 0.6, 0))
        end = long * (0.84 + 0.16 * math.sin(k * 2.4)) * (0.55 + 0.45 * math.sin(math.pi * (k + 0.5) / n))
        m.hang = lambda x, z=max(p[2], q[2]): 0.5 * (z - x[2] - 0.03) / long
        # Wider than its share, so that neighbours overlap.
        wide = (q - p) * 0.12
        rows = [[c + out * (0.004 + 0.034 * f + 0.006 * (k % 2)) - Z * end * f for c in (p - wide, q + wide)] for f in m.pick((0, 0.5, 1), (0, 1))]
        start = len(m.points)
        m.sheet(rows, "cord", on("h_body"), thickness=0.004)
        # A few cords each, not the whole width of the paint.
        for i in range(start, len(m.points)):
            m.skins[i] = horse_body.skin(np.array(m.points[i]))
            u, v = m.uvs[i]
            x, _, w, _ = REGIONS["cord"]
            m.uvs[i] = ((x + 6 + ((u * W - x) - 6) * 0.14 + (k * 7 % 10) * 0.08 * w) / W, v)
    m.hang = None


def tack(m, rank=False, held=True):
    """`rank`: a horse of the general or his guard. `held`: the rider has a hand
    free for the reins, else they lie on the pommel."""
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
    m.sheet(grid, "saddle", body, thickness=0.012)
    if m.detail >= 2:
        # Of the rest one sees the dark flaps, and two lines of the clan's colour.
        for s in (1, -1):
            ribbon(m, [[outside(vec(s * math.sin(a) * 0.30, -0.02 + q * 0.17, 1.05 + math.cos(a) * 0.33), 0.060) for q in (-1, 1)] for a in m.pick(0, 0, (0.45, 1.05, 1.60), (0.45, 1.60))], "leather", body)
        if m.detail == 2:
            for line in (BREAST, RUMP):
                ribbon(m, [[outside(p, 0.036) + Z * h for h in (0.022, -0.022)] for p in dense(line, 5)], "cord", body)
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
        if m.detail == 0:
            # Bound with cord, or gilded.
            around = [row[0] for row in flap] + flap[-1][1:-1] + [row[-1] for row in flap[::-1]]
            m.loft([(p, unit(vec(p[0], 0, p[2] - 1.05)) * 0.0075, unit(np.cross(unit(around[min(k + 1, len(around) - 1)] - around[max(k - 1, 0)]), unit(vec(p[0], 0, p[2] - 1.05)))) * 0.0050, k / 15, body) for k, p in enumerate(around)], "gold" if rank else "cord", 4, caps=(True, True))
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
    breast = dense(BREAST, n)
    rump = dense(RUMP, n)
    for line, big in ((breast, 1.0), (rump, 0.9)):
        pts = strap(m, line, 0.0150, 0.007, "cord", body, 0.007)
        if rank:
            fringe(m, pts, 0.165 * big)
        for k in range(1, len(pts) - 1, 2):
            tassel(m, pts[k] + vec(0, 0, -0.006) + unit(vec(pts[k][0], pts[k][1] * 0.5, 0)) * (0.026 if rank else 0.012), 0.120 * big, body)
    if m.detail == 0:
        # The crupper is tied to the saddle over the croup, and across it.
        for s in (1, -1):
            strap(m, dense([(s * 0.110, -0.27, 1.34), (s * 0.095, -0.50, 1.34), (s * 0.020, -0.79, 1.28)], 9), 0.0105, 0.006, "cord", body, 0.006)
        strap(m, dense([(0.235, -0.52, 1.15), (0.150, -0.54, 1.30), (0, -0.55, 1.33), (-0.150, -0.54, 1.30), (-0.235, -0.52, 1.15)], 11), 0.0105, 0.006, "cord", body, 0.007)
        for s in (1, -1):
            tassel(m, outside(vec(s * 0.090, -0.54, 1.32), 0.020), 0.085, body)
    bridle(m, held)
    for s, side in ((1, "r"), (-1, "l")):
        stirrup(m, s, on("foot_" + side), rank)


def bridle(m, held):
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
    # Reins, from the bit along the neck to the rider's left hand, or knotted on
    # the pommel.
    end = vec(-0.03, 0.335, 1.555) if held else vec(0, 0.215, 1.475)
    for s in (1, -1):
        bit, hand = at(0.440, -0.050, s * 0.056), end + X * s * 0.014
        line = dense([bit, (bit + vec(s * 0.12, 0.66, 1.47)) / 2 + vec(s * 0.030, 0, -0.045), vec(s * 0.120, 0.66, 1.47), vec(s * 0.085, 0.46, 1.525), hand], 17 if m.detail == 0 else 7 if m.level == 1 else 5 if m.level == 2 else 3)
        if m.detail < 2:
            line = [outside(p, 0.022) if animal().clay(p[None] * (s, 1, 1))[0] < 0.022 and p[1] > 0.40 and k else p for k, p in enumerate(line)]
        rings = []
        for k, p in enumerate(line):
            f = k / (len(line) - 1)
            d = unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)])
            side = unit(np.cross(d, X))
            rings.append((p, side * 0.0095, np.cross(d, side) * 0.0030, f, head if f < 0.05 else on("h_body") if f == 1 else rein_skin(p, f)))
        m.loft(rings, "cord", 4)
    if m.detail == 0:
        # What is left over hangs down from there.
        loop = dense([end, end + vec(-0.045, -0.005, -0.050), end + vec(-0.060, 0.0, -0.120), end + vec(-0.050, 0.012, -0.050), end], 9)
        m.loft([(p, X * 0.0030, unit(np.cross(X, unit(loop[min(k + 1, 8)] - loop[max(k - 1, 0)])) + Y * 0.01) * 0.0080, k / 8, body_hand(1)) for k, p in enumerate(loop)], "cord", 4)


def rein_skin(p, f):
    """Before the neck reins swing between it and the bit; then they lie on it."""
    if p[1] < 0.80:
        return on("h_body", "h_neck", float(smooth(0.34, 0.78, p[1])))
    return on("h_head", "h_neck", float(np.clip((f - 0.05) / 0.30, 0, 1)))


def body_hand(f):
    return on("h_neck", "h_body", float(np.clip((f - 0.2) / 0.8, 0, 1)))


def seated(p, side):
    """Where a place on a saddled horse is for the foot in the stirrup, at rest."""
    import motion

    pose = motion.solve("cav_yari", motion.mount(motion.base()))
    turn, foot = pose["foot_" + side]
    return turn.T @ (p - foot) + REST["foot_" + side]


def stirrup(m, s, skin, rank):
    """Abumi: a long open slipper of lacquered iron that holds the whole foot,
    its toe curled up and back over the instep."""
    f = REST["foot_r"] * vec(s, 1, 0)
    sole = [(-0.115, 0.034), (-0.05, 0.048), (0.05, 0.056), (0.13, 0.057), (0.185, 0.050), (0.215, 0.036)]
    keep = m.pick(range(6), (0, 2, 4, 5))
    m.loft([(f + vec(0, y, -0.012 + 0.05 * max(0, (y - 0.13) / 0.08) ** 2 + 0.010 * max(0, (-0.03 - y) / 0.08) ** 2), -X * w, Z * 0.010, k / 5, skin) for k, (y, w) in enumerate(sole) if k in keep], "scabbard", m.pick(8, 5), caps=(True, True))
    # Height above the sole, along the foot, half as wide.
    curl = [(0.196, -0.002, 0.048), (0.226, 0.018, 0.053), (0.243, 0.052, 0.056), (0.240, 0.090, 0.055), (0.218, 0.122, 0.050), (0.184, 0.142, 0.041), (0.150, 0.150, 0.028)]
    curl = curl if m.detail == 0 else curl[::2] if m.level == 1 else curl[::3]
    toe = [[f + vec(x * w, y - 0.034 * x * x, z - 0.012 * x * x * (z > 0.1)) for x in np.linspace(-1, 1, m.pick(7, 3))] for y, z, w in curl]
    m.sheet(toe, "scabbard", skin, thickness=0.010)
    if m.detail == 0:
        for e in (0, -1):
            rim = [row[e] for row in toe]
            m.loft([(p, X * 0.0048, unit(np.cross(X, unit(rim[min(k + 1, 6)] - rim[max(k - 1, 0)]))) * 0.0072, k / 6, skin) for k, p in enumerate(rim)], "gold" if rank else "iron", 4, caps=(True, True))
        # The buckle, and the strap that goes up under the flap of the saddle.
        ring = f + vec(0, 0.150, 0.178)
        m.box(ring - Z * 0.012, X * 0.015, Y * 0.004, Z * 0.024, "gold", skin)
        side = "r" if s > 0 else "l"
        end = seated(outside(vec(s * 0.27, 0.045, 1.165), 0.046), side)
        line = dense([ring, (ring + end) / 2 - X * s * 0.012, end], 5)
        m.loft([(p, Y * 0.0140, X * 0.0035, k / 4, skin) for k, p in enumerate(line)], "leather", 4, caps=(True, True))


@functools.cache
def _dressed(level, rank=False, held=True):
    m = Shape(level)
    animal().into(m, level, "horse", horse_body.skin, tuck(level))
    hair(m)
    tack(m, rank, held)
    return m


def horse(m, rank=False, held=True):
    """Horses differ in their tack; the game gives them their colours."""
    m.join(_dressed(m.level, rank, held))
