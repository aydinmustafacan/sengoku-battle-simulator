"""The horse: a stocky Kiso, about 1.35 m at the shoulder, with saddle, saddle
cloth, bridle and stirrups. Faces +y, hooves at z = 0."""
import math

import numpy as np

from shapes import unit, vec
from skeleton import REST, on

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)


def across(c, d, rx, ry, v, skin):
    """Ellipse square to d: rx sideways, ry up or down."""
    d = unit(d)
    return (c, X * rx, unit(np.cross(d, X)) * ry, v, skin)


def smooth_line(points, k):
    return points[min(k + 1, len(points) - 1)] - points[max(k - 1, 0)]


def trunk(m):
    n = m.pick(18, 10, 6, 5)
    body, neck, head = on("h_body"), on("h_neck"), on("h_head")
    barrel = [
        (-0.83, 1.12, 0.05, 0.08), (-0.77, 1.12, 0.17, 0.19), (-0.58, 1.10, 0.245, 0.27), (-0.28, 1.05, 0.262, 0.285),
        (0.05, 1.03, 0.270, 0.300), (0.32, 1.07, 0.240, 0.300), (0.54, 1.12, 0.180, 0.245), (0.68, 1.14, 0.075, 0.12),
    ]
    keep = m.pick(range(8), (0, 1, 2, 4, 6, 7), (1, 3, 6), (1, 6))
    m.loft([across(vec(0, y, z), Y, rx, rz, 0.3 + 0.7 * k / 7, body) for k, (y, z, rx, rz) in enumerate(barrel) if k in keep], "horse", n, caps=(True, True))
    line = [vec(0, 0.40, 1.16), vec(0, 0.60, 1.34), vec(0, 0.78, 1.54), vec(0, 0.92, 1.70)]
    size = [(0.135, 0.225), (0.105, 0.175), (0.080, 0.135), (0.066, 0.105)]
    skins = [on("h_body", "h_neck", 0.3), neck, on("h_neck", "h_head", 0.15), on("h_neck", "h_head", 0.6)]
    keep = m.pick(range(4), (0, 1, 3), (0, 3), (0, 3))
    m.loft([across(line[k], smooth_line(line, k), *size[k], 0.4 + 0.15 * k, skins[k]) for k in keep], "horse", m.pick(12, 8, 5, 4))
    nose = unit(vec(0, 0.40, -0.36))
    top = vec(0, 0.90, 1.715)
    skull = [(-0.03, 0.050, 0.060), (0.05, 0.082, 0.112), (0.16, 0.086, 0.118), (0.30, 0.060, 0.082), (0.44, 0.052, 0.062), (0.515, 0.040, 0.040)]
    keep = m.pick(range(6), (0, 1, 2, 4, 5), (0, 2, 5), (0, 5))
    m.loft([across(top + nose * t, nose, rx * m.pick(1, 1, 1.1, 1.4), ry * m.pick(1, 1, 1.1, 1.4), 0.75 - 0.6 * k / 5, head) for k, (t, rx, ry) in enumerate(skull) if k in keep], "horse", m.pick(12, 8, 5, 4), caps=(True, True))
    if m.detail < 2:
        for s in (1, -1):
            ear = top + vec(s * 0.048, 0.0, 0.055)
            m.tube(ear, ear + vec(s * 0.018, 0.012, 0.125), 0.027, 0.004, "horse", m.pick(6, 4), head, flat=0.5)
    if m.detail == 0:
        for s in (1, -1):
            m.box(top + nose * 0.13 + vec(s * 0.080, 0.0, 0.030), Y * 0.017, X * 0.010, Z * 0.013, "hilt", head)
            m.box(top + nose * 0.48 + vec(s * 0.040, 0.006, 0.018), Y * 0.010, X * 0.008, Z * 0.010, "horse_hair", head)
    # A short upright mane, and the forelock.
    crest = [vec(0, 0.38, 1.375), vec(0, 0.52, 1.51), vec(0, 0.69, 1.68), vec(0, 0.84, 1.815)]
    if m.detail < 3:
        keep = m.pick(range(4), range(4), (0, 3))
        grid = [[crest[k] + (vec(0, -0.55, 0.62) * 0.070 if up else vec(0, 0.03, -0.03)) for k in keep] for up in (1, 0)]
        at = len(m.points)
        m.sheet(grid, "horse_hair", neck, thickness=0.035)
        # Its front end belongs to the head.
        for i in range(at, len(m.points)):
            if m.points[i][1] > 0.76:
                m.skins[i] = on("h_neck", "h_head", 0.6)
    tail = [vec(0, -0.78, 1.27), vec(0, -0.90, 1.20), vec(0, -0.965, 0.95), vec(0, -0.965, 0.62), vec(0, -0.93, 0.42)]
    wide = [0.030, 0.045, 0.070, 0.060, 0.010]
    keep = m.pick(range(5), (0, 1, 2, 4), (0, 2, 4), (0, 4))
    m.loft([across(tail[k], smooth_line(tail, k), wide[k] * m.pick(1, 1, 1.2, 3), wide[k] * m.pick(1, 1, 1.2, 3), k / 4, on("h_tail")) for k in keep], "horse_hair", m.pick(8, 5, 4, 3), caps=(True, True))


def legs(m):
    n = m.pick(10, 6, 4, 3)
    for leg, thick in (("h_fl", 1), ("h_fr", 1), ("h_bl", 1.25), ("h_br", 1.25)):
        a, b, c = (REST[leg + k] for k in "123")
        s = np.sign(a[0])
        back = leg[2] == "b"
        one, two, hoof = leg + "1", leg + "2", leg + "3"
        up, low = b - a, c - b
        rows = [
            (a - up * 0.32 - X * s * 0.02, 0.085 * thick, 0.150 * thick, "h_body"),
            (a + up * 0.12, 0.080 * thick, 0.120 * thick, one),
            (a + up * 0.55, 0.055 * thick, 0.072 * thick, one),
            (a + up * 0.95, 0.044, 0.052 if not back else 0.062, on(one, two, 0.5)),
            (b + low * 0.18, 0.037, 0.044, two),
            (b + low * 0.65, 0.028, 0.032, two),
            (c + low * 0.02, 0.035, 0.040, on(two, hoof, 0.5)),
            (c + vec(0, 0.022, -0.055), 0.033, 0.036, hoof),
        ]
        keep = m.pick(range(8), (0, 1, 3, 5, 7), (0, 3, 7), (0, 7))
        # Loft downwards: the ring's axes must turn with it.
        m.loft([across(p, vec(0, 0, -1), rx * m.pick(1, 1, 1.15, 1.3), ry * m.pick(1, 1, 1.15, 1.3), 0.75 - 0.75 * k / 7, on(skin) if isinstance(skin, str) else skin) for k, (p, rx, ry, skin) in enumerate(rows) if k in keep], "horse", n)
        foot = vec(c[0], c[1] + 0.03, 0)
        m.loft([across(foot + Z * 0.062, -Z, 0.040, 0.046, 0, on(hoof)), across(foot + vec(0, 0.012, 0.0), -Z, 0.054, 0.062, 1, on(hoof))], "leather", m.pick(10, 6, 4, 3), caps=(m.detail < 2, m.detail < 2))


def tack(m):
    body = on("h_body")
    # Saddle cloth, hugging the barrel.
    cols, rows = m.pick(11, 7, 5, 4), m.pick(4, 3, 2, 2)
    grid = []
    for r in range(rows):
        y = -0.36 + 0.66 * r / (rows - 1)
        grid.append([vec(math.sin(a) * 0.292, y, 1.045 + math.cos(a) * 0.322) for a in np.linspace(1.95, -1.95, cols)])
    m.sheet(grid, "coat", body, thickness=0.014)
    if m.detail >= 2:
        return
    # Saddle: a seat between two arched boards.
    m.box(vec(0, -0.03, 1.385), X * 0.135, Y * 0.20, Z * 0.022, "leather", body)
    for y, h in ((0.17, 0.085), (-0.23, 0.070)):
        m.box(vec(0, y, 1.41 + h / 2), X * 0.145, Y * 0.018, Z * h, "scabbard", body, taper=1.35)
        if m.detail == 0:
            m.box(vec(0, y, 1.415 + h * 1.5), X * 0.150, Y * 0.022, Z * 0.008, "gold", body)
    # Breast strap and crupper with red tufts, in the clan's colour.
    strap = [vec(s * x, y, z) for s, pts in ((1, ((0.285, 0.10, 1.12), (0.235, 0.42, 1.08), (0.10, 0.69, 1.06))), (-1, ((0.10, 0.69, 1.06), (0.235, 0.42, 1.08), (0.285, 0.10, 1.12)))) for x, y, z in pts]
    rump = [vec(s * x, y, z) for s, pts in ((1, ((0.285, -0.20, 1.12), (0.262, -0.58, 1.14), (0.10, -0.83, 1.16))), (-1, ((0.10, -0.83, 1.16), (0.262, -0.58, 1.14), (0.285, -0.20, 1.12)))) for x, y, z in pts]
    for line in (strap, rump):
        for a, b in zip(line, line[1:]):
            m.tube(a, b, 0.016, 0.016, "cord", m.pick(5, 3), body, caps=(False, False))
            if m.detail == 0:
                for f in (0.25, 0.75):
                    p = a + (b - a) * f
                    m.tube(p, p - Z * 0.13, 0.012, 0.028, "cord", 5, body)
    head = on("h_head")
    top, nose = vec(0, 0.90, 1.715), unit(vec(0, 0.40, -0.36))
    if m.detail == 0:
        # Bridle: a band over the nose, one behind the ears, and cheek straps.
        for t, rx, ry in ((0.045, 0.086, 0.116), (0.31, 0.064, 0.086)):
            m.loft([across(top + nose * (t + d), nose, rx, ry, k, head) for k, d in enumerate((-0.010, 0.010))], "cord", 12)
        for s in (1, -1):
            m.tube(top + nose * 0.05 + X * s * 0.087, top + nose * 0.31 + X * s * 0.065, 0.007, 0.007, "cord", 4, head, caps=(False, False))
    # Reins, from the bit to the rider's left hand.
    for s in (1, -1):
        bit, hand = top + nose * 0.40 + X * s * 0.062, vec(-0.03 + s * 0.04, 0.34, 1.56)
        a = [m.vertex(bit + Z * d, m.uv("cord", 0, k), head) for k, d in enumerate((-0.009, 0.009))]
        mid = (bit + hand) / 2 + vec(s * 0.05, 0, -0.10)
        b = [m.vertex(mid + Z * d, m.uv("cord", 0.5, k), on("h_neck")) for k, d in enumerate((-0.009, 0.009))]
        c = [m.vertex(hand + Z * d, m.uv("cord", 1, k), body) for k, d in enumerate((-0.009, 0.009))]
        for p, q in ((a, b), (b, c)):
            m.faces += [(p[0], q[0], q[1], p[1]), (p[1], q[1], q[0], p[0])]
    # Stirrups hold the whole foot.
    for s, side in ((1, "r"), (-1, "l")):
        f = REST["foot_" + side] * vec(1, 1, 0)
        m.box(f + vec(0, 0.05, -0.012), X * 0.055, Y * 0.13, Z * 0.012, "scabbard", on("foot_" + side))
        if m.detail == 0:
            m.box(f + vec(0, 0.185, 0.05), X * 0.050, Y * 0.012, Z * 0.06, "gold", on("foot_" + side))


def horse(m):
    trunk(m)
    legs(m)
    tack(m)
