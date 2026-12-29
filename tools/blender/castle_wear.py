"""What shot and fire leave of a castle's parts while they still stand: holes in
roofs and walls with the rafters bare in them. `m` is a castle.Plant whose
`holes` are balls (middle, radius) of what is gone; its panels and quads leave
out what lies in them, see `tear`."""
import math

import numpy as np

from nature import Z
from shapes import unit, vec


def depth(m, p):
    """How far a point is from the nearest hole's middle: below 1 it is gone."""
    ragged = 0.13 * (math.sin(p[0] * 4.1 + p[2] * 2.3) + math.sin(p[1] * 3.7 - p[2] * 3.1 + 1.0))
    return min((np.linalg.norm(p - c) / r for c, r in m.holes), default=9.0) + ragged


def gone(m, p):
    return not m.whole and m.detail < 3 and bool(m.holes) and depth(m, np.asarray(p, float)) < 1


def tear(m, points, uvs, shades, normals, lath=False):
    """Cuts four corners into tiles and says what is left: (kind, points, uvs,
    shades, normals), "face" or "lath" where the plaster is off. None: all of it."""
    if m.whole or m.detail > 2 or not m.holes:
        return None
    points = [np.asarray(p, float) for p in points]
    middle = sum(points) / 4
    size = max(np.linalg.norm(p - middle) for p in points)
    if all(np.linalg.norm(middle - c) > r * 1.4 + size for c, r in m.holes):
        return None
    step = m.pick(0.42, 0.55, 1.1) * m.coarse
    edge = lambda i, j: np.linalg.norm(points[i] - points[j])
    n = max(1, math.ceil(max(edge(0, 1), edge(3, 2)) / step))
    k = max(1, math.ceil(max(edge(0, 3), edge(1, 2)) / step))

    def mix(of, u, v):
        a, b, c, d = (np.asarray(x, float) for x in of)
        return (a * (1 - u) + b * u) * (1 - v) + (d * (1 - u) + c * u) * v

    def rim(v, u, into):
        """Where the edge of a hole crosses height v, near u; `into` what stays."""
        there = lambda x: depth(m, mix(points, x, v)) >= 1
        a, b = (min(max(u + into * x / n, 0), 1) for x in (-0.9, 0.9))
        if there(a):
            return a
        if not there(b):
            return b
        for _ in range(7):
            c = (a + b) / 2
            a, b = (a, c) if there(c) else (c, b)
        return b

    out = []
    for j in range(k):
        kinds = []
        for i in range(n):
            far = depth(m, mix(points, (i + 0.5) / n, (j + 0.5) / k))
            kinds.append("gone" if far < (0.68 if lath else 1) else "lath" if far < 1 else "singed" if m.charred and far < 1.35 and m.detail < 2 else "face")
        i = 0
        while i < n:
            e = i + 1
            # Whole stretches stay in one piece.
            while kinds[i] != "singed" and e < n and kinds[e] == kinds[i]:
                e += 1
            if kinds[i] != "gone":
                low, high = j / k, (j + 1) / k
                ends = [(i / n, e / n)] * 2
                if m.round:
                    ends = [(rim(v, i / n, 1) if i and kinds[i - 1] == "gone" else i / n, rim(v, e / n, -1) if e < n and kinds[e] == "gone" else e / n) for v in (low, high)]
                    ends = [(a, max(a, b)) for a, b in ends]
                spots = [(ends[0][0], low), (ends[0][1], low), (ends[1][1], high), (ends[1][0], high)]
                p = [mix(points, *s) for s in spots]
                shade = [float(mix(shades, *s)) for s in spots]
                if kinds[i] == "singed":
                    shade = [s * (0.35 + 0.65 * min(max((depth(m, q) - 1) / 0.35, 0), 1)) for s, q in zip(shade, p)]
                out.append(("lath" if kinds[i] == "lath" else "face", p, [mix(uvs, *s) for s in spots], shade, [mix(normals, *s) for s in spots]))
            i = e
    return out


def bones(m, surf, wide, seed=0):
    """Charred rafters in the holes of a slope `surf(t, f)`, t along it, f up it."""
    if m.whole or m.detail > 2 or not m.holes:
        return
    r = np.random.default_rng(400 + seed)
    m.whole = True
    n = max(2, round(wide / m.pick(0.55, 0.8, 1.6) * m.coarse ** 0.5))
    steps = 12
    for i in range(1, n):
        t = i / n
        open_at = [depth(m, surf(t, k / steps)) < 1.08 for k in range(steps + 1)]
        if not any(open_at):
            continue
        a, b = open_at.index(True), steps - open_at[::-1].index(True)
        a, b = max(a - 0.5, 0) / steps, min(b + 0.5, steps) / steps
        if r.uniform() < 0.35:
            # Burnt through, or shot off.
            b = a + (b - a) * r.uniform(0.3, 0.7)
        p, q = surf(t, a) - Z * 0.17, surf(t, b) - Z * 0.17
        if np.linalg.norm(q - p) < 0.2:
            continue
        along = unit(q - p)
        side = np.cross(along, Z)
        if np.linalg.norm(side) > 0.05:
            side = unit(side)
            m.block((p + q) / 2, side * 0.065, np.cross(side, along) * 0.08, (q - p) / 2, "beam", shade=(0.26, 0.34) if m.charred else (0.55, 0.7))
    m.whole = False


def hollow(m, w, d, low, high, at=vec(0, 0, 0)):
    """The dark inside of a storey, for whoever looks in through a hole."""
    if m.holes and m.detail < 3:
        m.whole = True
        m.block(at + Z * (low + high) / 2, vec(w - 0.4, 0, 0), vec(0, d - 0.4, 0), Z * ((high - low) / 2 - 0.1), "dark", shade=(0.5, 0.6))
        m.whole = False


def keep_holes(floors, badly):
    """Of a keep: some roofs and walls shot open; later its top is going."""
    out = []
    for k, (a, b, z, tall) in enumerate(floors):
        top, eave = k == len(floors) - 1, z + tall + 0.45
        s = 1 if k % 2 == 0 else -1
        if top:
            out += [(vec(0.55 * a, 0.45 * b, eave + 0.9), 1.6)]
            if badly:
                out += [(vec(0.8 * a, 0, eave + 2.0), 0.72 * a), (vec(-0.5 * a, -0.7 * b, eave + 0.6), 1.9), (vec(-0.45 * a, b, z + 0.55 * tall), 1.0)]
            continue
        out += [(vec(s * 0.62 * a, b + 0.6, eave), 1.6), (vec(-s * (a + 0.5), -0.25 * b, eave), 1.4), (vec(-s * 0.35 * a, -b, z + 0.55 * tall), 1.1)]
        if badly:
            out += [(vec(-s * 0.55 * a, b + 0.5, eave), 2.0), (vec(s * 0.25 * a, b, z + 0.55 * tall), 1.2), (vec(s * a, 0.3 * b, z + 0.5 * tall), 1.3), (vec(s * 0.2 * a, -b - 0.5, eave), 2.1)]
    return out
