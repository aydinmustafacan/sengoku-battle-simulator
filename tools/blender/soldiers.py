"""Soldiers of about 1575.

Ashigaru, the common foot soldier: conical iron hat (jingasa), plate cuirass
with a skirt of lames (okegawa-do, kusazuri), armoured sleeves and shins (kote,
suneate), straw sandals and a flag on the back (sashimono). Samurai: a ribbed
helmet with neck guard and crest (kabuto, shikoro, maedate), an iron half mask,
laced armour with large shoulder plates (sode) and thigh guards (haidate).
Warrior monks (sohei): a dark robe with wide sleeves over a plain cuirass, a
stole (kesa) in the clan's colour and a white cowl that leaves only the eyes.
The shapes are a little bolder than life, so that they read from far away."""
import math

import numpy as np

from shapes import Shape, unit, vec
from horse import horse, lock
import man_body
from skeleton import REST, on

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)

# Model, named after its unit: how it moves (see motion.py) and what it wears.
MODELS = {
    "yari_ashigaru": ("yari", "ashigaru"),
    "yumi_ashigaru": ("yumi", "ashigaru"),
    "teppo_ashigaru": ("teppo", "ashigaru"),
    "yari_samurai": ("yari", "samurai"),
    "katana_samurai": ("katana", "samurai"),
    "naginata_samurai": ("naginata", "samurai"),
    "yumi_samurai": ("yumi", "samurai"),
    "yari_cavalry": ("cav_yari", "samurai"),
    "bow_cavalry": ("cav_yumi", "samurai"),
    "general": ("cav_katana", "general"),
    # The general's mounted bodyguard.
    "hatamoto": ("cav_yari", "hatamoto"),
    "naginata_monk": ("naginata", "monk"),
    "yumi_monk": ("yumi", "monk"),
    "teppo_samurai": ("teppo", "samurai"),
    "katana_cavalry": ("cav_katana", "samurai"),
}


# Headgear in the model of which each man wears one; the game picks. Ashigaru:
# hat, headband or iron cap. Samurai: horns, crescent, sun disc or antlers on
# the helmet, or one shaped like a tall court cap.
HAT, HEADBAND, CAP = 1, 2, 3
HORNS, CRESCENT, DISC, ANTLERS, TALL = 1, 2, 3, 4, 5
# What some have besides: a beard, a straw cape in rain and snow, an iron mask,
# a surcoat.
BEARD, CAPE, MASK, COAT = 7, 8, 9, 10
# Monks wear this or the headband.
COWL = 11


def ring(c, rx, ry, v, skin=None, tilt=0.0):
    """Horizontal ellipse, tilted about x."""
    y = vec(0, math.cos(tilt), math.sin(tilt))
    return (c, X * rx, y * ry, v) + ((skin,) if skin else ())


def limb_ring(c, d, r, v, skin, flat=1.0):
    """Ellipse square to a limb that runs downwards along d."""
    d = unit(-d)
    x = unit(X - d * np.dot(X, d))
    return (c, x * r, np.cross(d, x) * r * flat, v, skin)


def mix_skins(s, t, f):
    """Part way between two skins, with the two bones that matter most."""
    share = {}
    for (a, b, w), k in ((s, 1 - f), (t, f)):
        share[a] = share.get(a, 0) + (1 - w) * k
        share[b] = share.get(b, 0) + w * k
    best = sorted(share.items(), key=lambda i: -i[1])[:2]
    if len(best) == 1 or best[1][1] < 0.004:
        return (best[0][0], best[0][0], 0.0)
    return (best[0][0], best[1][0], best[1][1] / (best[0][1] + best[1][1]))


def curve(p, t):
    """Catmull-Rom through the rows of p at t in 0..len-1."""
    i = min(int(t), len(p) - 2)
    f = t - i
    a, b, c, d = p[max(i - 1, 0)], p[i], p[i + 1], p[min(i + 2, len(p) - 1)]
    return 0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f * f + (3 * b - a - 3 * c + d) * f**3)


def finer(rings, per):
    """Rounds the profile of a loft: `per` rings for every one given."""
    if per <= 1:
        return list(rings)
    c, x, y, v = (np.array([np.atleast_1d(r[k]) for r in rings], float) for k in range(4))
    out = []
    for k in range((len(rings) - 1) * per + 1):
        t = k / per
        i = min(int(t), len(rings) - 2)
        skin = mix_skins(rings[i][4], rings[i + 1][4], t - i) if len(rings[0]) > 4 else None
        at = (curve(c, t), curve(x, t), curve(y, t), float(v[i, 0] + (v[i + 1, 0] - v[i, 0]) * (t - i)))
        out.append(at + ((skin,) if skin else ()))
    return out


def garment(m, rings, region, n, per, push=None, caps=(False, False), turn=0.0, tiles=1):
    """Cloth around a limb. `push(angle, t)` moves it outwards, for folds; t runs
    from 0 to 1 along the rings."""
    rings = finer(rings, per if m.detail < 2 else 1)
    rows = []
    for k, (c, ax, ay, v, skin) in enumerate(rings):
        t = k / (len(rings) - 1)
        row = []
        for i in range(n + 1):
            a = (i / n) * math.tau + turn
            out = ax * math.cos(a) + ay * math.sin(a)
            if push and m.detail < 2:
                out = out * (1 + push(a, t) / max(np.linalg.norm(out), 1e-6))
            u = i / n * tiles
            row.append(m.vertex(c + out, m.uv(region, u if tiles == 1 else abs((u + 1) % 2 - 1), v), skin))
        rows.append(row)
    for a, b in zip(rows, rows[1:]):
        for i in range(n):
            m.faces.append((a[i], a[i + 1], b[i + 1], b[i]))
    for want, row, flip in ((caps[0], rows[0], True), (caps[1], rows[-1], False)):
        if want:
            m.faces.append(tuple(reversed(row[:-1])) if flip else tuple(row[:-1]))


def folds(seed, deep, across=5, down=1.0, bunch=()):
    """Folds that run along a limb and gather at joints: `bunch` holds places
    (t, width, depth) where cloth is pushed together into rolls."""
    r = np.random.default_rng(seed)
    waves = [(k, r.uniform(0, math.tau), r.uniform(-1, 1) * 3 * down, r.uniform(0.5, 1) / math.sqrt(k)) for k in range(2, 2 + across)]

    def push(a, t):
        d = sum(w * (1 - abs(math.sin(0.5 * k * a + p + twist * t))) ** 2 for k, p, twist, w in waves)
        d = (d / sum(w[3] for w in waves) - 0.35) * 2 * deep
        for at, wide, much in bunch:
            near = math.exp(-(((t - at) / wide) ** 2))
            d += much * near * (0.35 + 0.65 * math.sin((t - at) / wide * 5.5 + 1.1 * math.sin(a + seed) + 0.6 * math.sin(3 * a)))
        return d

    return push


def plate(m, point, rows, cols, region, skin, thick=0.004, uv=(0, 0, 1, 1), rim=True):
    """A curved plate: point(s, t) with s, t in 0..1, across and from the top
    down, seen from the side where across × up points at you."""
    grid = np.array([[point(c / (cols - 1), r / (rows - 1)) for c in range(cols)] for r in range(rows)])
    du, dv = np.gradient(grid, axis=1), -np.gradient(grid, axis=0)
    n = np.cross(du, dv)
    n /= np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-9)
    u0, v0, u1, v1 = uv
    of = lambda p: skin(p) if callable(skin) else skin
    at = lambda r, c: m.uv(region, u0 + (u1 - u0) * c / (cols - 1), v1 - (v1 - v0) * r / (rows - 1))
    front = [[m.vertex(grid[r, c], at(r, c), of(grid[r, c])) for c in range(cols)] for r in range(rows)]
    back = [[m.vertex(grid[r, c] - n[r, c] * thick, at(r, c), of(grid[r, c])) for c in range(cols)] for r in range(rows)]
    for r in range(rows - 1):
        for c in range(cols - 1):
            m.faces.append((front[r + 1][c], front[r + 1][c + 1], front[r][c + 1], front[r][c]))
            m.faces.append((back[r][c], back[r][c + 1], back[r + 1][c + 1], back[r + 1][c]))
    if rim:
        edge = [(r, 0) for r in range(rows)] + [(rows - 1, c) for c in range(1, cols)] + [(r, cols - 1) for r in range(rows - 2, -1, -1)] + [(0, c) for c in range(cols - 2, 0, -1)]
        a = [m.vertex(grid[e], at(*e), of(grid[e])) for e in edge]
        b = [m.vertex(grid[e] - n[e] * thick, at(*e), of(grid[e])) for e in edge]
        for i in range(len(edge)):
            j = (i + 1) % len(edge)
            m.faces.append((a[i], b[i], b[j], a[j]))


def cordon(m, line, r, region, skin, n=5, flat=1.0):
    """A cord or rolled edge along points."""
    rings = []
    for k, p in enumerate(line):
        d = unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)])
        x = unit(np.cross(d, Z if abs(d[2]) < 0.9 else Y))
        rings.append((p, x * r, np.cross(d, x) * r * flat, k / (len(line) - 1), skin(p) if callable(skin) else skin))
    m.loft(rings, region, n, caps=(True, True))


def legs(m):
    n = m.pick(26, 11, 4, 3)
    for s, side in ((1, "r"), (-1, "l")):
        hip, knee, foot = REST["thigh_" + side], REST["shin_" + side], REST["foot_" + side]
        thigh, shin, ankle = "thigh_" + side, "shin_" + side, "foot_" + side
        down, lower = knee - hip, foot - knee
        at = lambda t: hip + down * t
        fore = vec(0, 1, 0)
        # Trousers: wide at the thigh, blousing over the band below the knee.
        cloth = [
            limb_ring(at(1.19) - fore * 0.004, down, 0.052, 0.0, on(shin)),
            limb_ring(at(1.15), down, 0.068, 0.05, on(shin, thigh, 0.1)),
            limb_ring(at(1.06) + fore * 0.004, down, 0.079, 0.14, on(thigh, shin, 0.70)),
            limb_ring(at(0.95) + fore * 0.004, down, 0.081, 0.26, on(thigh, shin, 0.42)),
            limb_ring(at(0.76), down, 0.083, 0.42, on(thigh, shin, 0.06)),
            limb_ring(at(0.42) + fore * 0.004, down, 0.094, 0.68, on(thigh)),
            limb_ring(at(0.08), down, 0.103, 0.90, on(thigh, "hips", 0.40), 1.08),
            limb_ring(at(-0.12) - X * s * 0.006, down, 0.092, 1.0, on("hips"), 1.05),
        ]
        push = folds(3 + s, m.pick(0.0130, 0.009), bunch=((0.20, 0.11, 0.0095), (0.86, 0.10, 0.006)))
        garment(m, [cloth[i] for i in m.pick(range(8), (0, 2, 4, 5, 7), (0, 5, 7), (0, 7))], "hemp", n, m.pick(3, 1), push)
        # Shin guards over gaiters, with a calf behind them.
        calf = lambda t, r, back, v, sk, flat=1.08: limb_ring(knee + lower * t - fore * back, lower, r, v, sk, flat)
        guard = [
            calf(1.03, 0.0415, 0.010, 0.0, on(ankle, shin, 0.5)),
            calf(0.88, 0.0400, 0.006, 0.1, on(shin)),
            calf(0.62, 0.0460, 0.008, 0.4, on(shin)),
            calf(0.36, 0.0560, 0.013, 0.7, on(shin)),
            calf(0.18, 0.0560, 0.009, 0.88, on(shin)),
            calf(0.08, 0.0530, 0.003, 1.0, on(shin)),
        ]
        garment(m, [guard[i] for i in m.pick(range(6), (0, 2, 3, 5), (0, 5), (0, 5))], "splints", m.pick(20, 9, 4, 3), m.pick(2, 1), turn=-math.pi / 2)
        if m.detail == 0:
            for t, r, back in ((0.90, 0.041, 0.0), (0.20, 0.0585, 0.009)):
                m.loft([calf(t + d, r, back, k, on(shin)) for k, d in enumerate((0.012, -0.012))], "cord", 14)
        # The foot in a straw sandal, tied over the instep.
        f = foot * vec(1, 1, 0)
        if m.detail == 2:
            man_body.foot().blob(m, "foot", vec(0, 0.05, 0.06), [(f + vec(0, -0.05, 0.05), X * 0.034, Y * 0.045, 0, on(ankle)), (f + vec(0, 0.06, 0.035), X * 0.042, Y * 0.11, 1, on(ankle))][::-1], 4)
        elif m.detail < 2:
            man_body.foot().into(m, m.level, "foot", lambda p: on(ankle), lambda p: f + p * vec(1, 1, 1) + vec(0, 0.012, 0), mirror=-s)
        sole = [(-0.082, 0.020), (-0.066, 0.034), (-0.01, 0.034), (0.05, 0.038), (0.11, 0.046), (0.150, 0.042), (0.178, 0.026)]
        m.loft([(f + vec(s * 0.002, y, 0.0075), -X * w, Z * 0.0075, k / 6, on(ankle)) for k, (y, w) in enumerate(sole) if k in m.pick(range(7), (0, 2, 4, 6), (0, 4, 6), (0, 6))], "straw", m.pick(8, 5, 4, 3), caps=(True, True))
        if m.detail == 0:
            lift = lambda x, y, z: f + vec(x, y + 0.012, z)
            for line in (
                [lift(-0.044, 0.020, 0.012), lift(-0.036, 0.030, 0.052), lift(0.0, 0.040, 0.072), lift(0.036, 0.030, 0.052), lift(0.044, 0.020, 0.012)],
                [lift(-0.040, -0.050, 0.020), lift(-0.036, 0.004, 0.072), lift(0.0, 0.026, 0.092), lift(0.036, 0.004, 0.072), lift(0.040, -0.050, 0.020)],
                [lift(-s * 0.014, 0.150, 0.026), lift(-s * 0.010, 0.095, 0.054), lift(0, 0.040, 0.076)],
            ):
                cordon(m, dense(line, 11), 0.0042, "straw", on(ankle), 4)


def dense(points, n):
    p = np.array(points, float)
    return [curve(p, t) for t in np.linspace(0, len(p) - 1, n)]


def skirt(m, lames="lames", long=0.0):
    """Kusazuri: panels of laced lames that hang from the cuirass."""
    m.hang = lambda p: 0.75 * (0.96 - p[2]) / 0.25
    if m.detail >= 2:
        n = m.pick(0, 0, 6, 4)
        top, low = ring(vec(0, 0, 1.0), 0.160, 0.122, 1.0, on("hips")), ring(vec(0, 0.01, 0.74), 0.215, 0.175, 0.0, on("hips"))
        m.loft([low, top], lames, n)
        m.hang = None
        return
    panels, rows = 7, m.pick(5, 2)
    for k in range(panels):
        mid = math.tau * (k + 0.5) / panels + math.pi / 2
        # Panels in front and behind move with the leg below them.
        leg = "thigh_r" if math.cos(mid) > 0.12 else "thigh_l" if math.cos(mid) < -0.12 else "hips"
        half = math.tau / panels / 2
        for r in range(rows):
            t0, t1 = r / rows, (r + 1.22) / rows

            def point(s, t, k=k, r=r):
                f = t0 + (t1 - t0) * t
                a = mid + (2 * s - 1) * half * (0.86 + 0.02 * r)
                # Each lame tucks under the one above.
                out = 0.0045 * t + 0.0016 * math.sin(k * 2.1 + r) - 0.004 * abs(2 * s - 1) ** 2
                return vec(math.cos(a) * (0.160 + 0.062 * f + out), math.sin(a) * (0.120 + 0.060 * f + out), 0.985 - (0.255 + long) * f)

            plate(m, point, 2, m.pick(6, 3), lames, on("hips", leg, 0.55 * (t0 + t1) / 2), 0.0035, (0, 1 - (r + 1) / rows, 1, 1 - r / rows) if m.detail else (0, 0, 1, 1))
        if m.detail == 0:
            # Cords that tie the panel to the cuirass.
            for s in (-0.6, 0.0, 0.6):
                a = mid + s * half
                p = lambda z, o: vec(math.cos(a) * (0.160 + o), math.sin(a) * (0.120 + o), z)
                cordon(m, [p(1.012, 0.004), p(0.990, 0.009), p(0.966, 0.005)], 0.0042, "cord", on("hips"), 4)
    m.hang = None


BODY = np.array([  # height, half width, half depth, how far forward
    (0.970, 0.163, 0.126, 0.000), (1.020, 0.157, 0.123, 0.002), (1.090, 0.164, 0.131, 0.006), (1.170, 0.180, 0.143, 0.009),
    (1.250, 0.189, 0.146, 0.009), (1.320, 0.182, 0.136, 0.006), (1.375, 0.160, 0.118, 0.000), (1.400, 0.140, 0.104, -0.004),
])


def trunk(a, z, out=0.0):
    """A place on the cuirass, a = 0 in front, turning to his left."""
    w, d, y = (np.interp(z, BODY[:, 0], BODY[:, k]) for k in (1, 2, 3))
    c, s = math.cos(a), math.sin(a)
    # A little squarer than an ellipse.
    r = (abs(s) ** 2.35 + abs(c) ** 2.35) ** (-1 / 2.35)
    return vec(-s * r * (w + out), y + c * r * (d + out), z)


def neckline(a):
    """How high the cuirass reaches: open at the neck, cut out under the arms."""
    c = math.cos(a)
    arm = math.exp(-(((abs(a) - 1.62) / 0.55) ** 4))
    return (1.340 if c > 0 else 1.372) - 0.125 * arm


def torso(m, plate_region="cuirass", lames="lames"):
    chest = on("chest")

    def follow(p):
        z = p[2]
        return on("hips", "spine", min(max((z - 0.95) / 0.10, 0), 1)) if z < 1.05 else on("spine", "chest", min(max((z - 1.05) / 0.12, 0), 1))

    if m.detail >= 2:
        do = [(0.965, 0.166, 0.126, 0.0), (1.22, 0.190, 0.146, 0.55), (1.31, 0.176, 0.132, 0.78), (1.400, 0.085, 0.075, 1.0)]
        m.loft([ring(vec(0, 0.004, z), x, y, v, follow(vec(0, 0, z))) for z, x, y, v in do[:: m.pick(1, 1, 1, 1)]], plate_region, m.pick(0, 0, 6, 4), caps=(False, True), turn=-math.pi / 2)
        return
    # The coat below the armour, rising to the neck.
    n = m.pick(26, 12)
    coat = [(0.850, 0.146, 0.114, 0.000), (0.960, 0.146, 0.110, 0.000), (1.100, 0.150, 0.114, 0.0), (1.270, 0.170, 0.116, 0.0), (1.355, 0.146, 0.096, -0.008), (1.395, 0.098, 0.074, -0.016), (1.432, 0.063, 0.063, -0.018)]
    garment(m, [ring(vec(0, y, z), w, d, k / 6, follow(vec(0, 0, z))) for k, (z, w, d, y) in enumerate(coat) if k in m.pick(range(7), (0, 1, 3, 4, 6))], "sleeve", n, m.pick(3, 1), folds(9, 0.004, bunch=((0.75, 0.2, 0.002),)), turn=-math.pi / 2)
    # Crossed collars, his left over his right.
    if m.detail == 0:
        for s, over in ((1, 0.0), (-1, 0.0035)):
            line = [vec(0.0, -0.078, 1.438), vec(s * 0.052, -0.052, 1.440), vec(s * 0.066, -0.004, 1.424), vec(s * 0.052, 0.044, 1.398), vec(s * 0.022, 0.084, 1.360), vec(-s * 0.012, 0.112, 1.315)]
            pts = dense(line, 15)

            def band(q, t, pts=pts, s=s, over=over):
                p = curve(np.array(pts), (q if s < 0 else 1 - q) * (len(pts) - 1))
                out = unit(vec(p[0], p[1] + 0.018, 0.0))
                return p + out * (0.004 + over + 0.010 * t) - Z * 0.030 * t

            plate(m, band, 3, 15, "hemp", chest, 0.004, (0.1, 0.62, 0.9, 0.95))
    # The cuirass: hoops of iron, each lapping over the next, or laced rows.
    hoops = 6 if plate_region == "cuirass" else 7
    cols, per = m.pick(45, 17), m.pick(4, 1)
    rows = hoops * per + 1
    base, high = 0.972, 1.385
    skins = []
    for face in (0, 1):
        grid = []
        for r in range(rows):
            v = r / (rows - 1)
            line = []
            for c in range(cols):
                a = math.pi * (2 * c / (cols - 1) - 1)
                top = neckline(a)
                z = base + (high - base) * v
                f = (v * hoops) % 1 if r < rows - 1 else 1
                step = 0.0050 * (1 - f) if z < 1.30 else 0.0025
                z = min(z, top)
                p = trunk(a, z, step + 0.004 - 0.007 * face)
                line.append(m.vertex(p, m.uv(plate_region, c / (cols - 1), (z - base) / (high - base)), follow(p)))
            grid.append(line)
        skins.append(grid)
        for r in range(rows - 1):
            for c in range(cols - 1):
                q = (grid[r][c + 1], grid[r][c], grid[r + 1][c], grid[r + 1][c + 1])
                if m.points[q[0]][2] != m.points[q[3]][2] or m.points[q[1]][2] != m.points[q[2]][2]:
                    m.faces.append(tuple(reversed(q)) if face == 0 else q)
    # Its edges are rolled and bound.
    around = [math.pi * (2 * c / 72 - 1) for c in range(73)] if m.detail == 0 else [math.pi * (2 * c / 16 - 1) for c in range(17)]
    binding = "cord" if plate_region == "cuirass" else "gold"
    cordon(m, [trunk(a, neckline(a), 0.001) for a in around], m.pick(0.0050, 0.006), binding, follow, m.pick(6, 3))
    cordon(m, [trunk(a, base, 0.006) for a in around], m.pick(0.0045, 0.006), binding, follow, m.pick(6, 3))
    # Sash, tied in front, and straps over the shoulders.
    m.loft([ring(vec(0, 0.001, z), w, d, k / 3, on("hips", "spine", 0.5)) for k, (z, w, d) in enumerate(((0.985, 0.172, 0.134), (0.995, 0.177, 0.139), (1.012, 0.177, 0.139), (1.022, 0.170, 0.133)))], "cord", m.pick(26, 10))
    if m.detail == 0:
        m.hang = lambda p: (0.99 - p[2]) / 0.12
        for s, z in ((1, 0.955), (-1, 0.935)):
            cordon(m, dense([vec(s * 0.004, 0.146, 1.003), vec(s * 0.020, 0.158, 0.985), vec(s * 0.026, 0.165, z), vec(s * 0.022, 0.172, z - 0.05)], 8), 0.0085, "cord", on("hips"), 6, 0.6)
        m.hang = None
        m.loft([(vec(x, 0.150, 1.003), Y * r, Z * r * 1.3, k / 2, on("hips")) for k, (x, r) in enumerate(((-0.018, 0.006), (0.0, 0.012), (0.018, 0.006)))], "cord", 7, caps=(True, True))
    for s in (1, -1):
        line = dense([trunk(-s * 0.62, 1.325, 0.006), vec(s * 0.112, 0.090, 1.378), vec(s * 0.110, 0.020, 1.418), vec(s * 0.108, -0.050, 1.418), trunk(-s * 2.52, 1.362, 0.006)], m.pick(11, 5))

        def strap(q, t, line=line):
            p = curve(np.array(line), t * (len(line) - 1))
            return p + X * (q - 0.5) * 0.050 + Z * (-0.010 * (2 * q - 1) ** 2 + 0.003)

        plate(m, strap, m.pick(11, 5), m.pick(5, 2), "leather" if lames == "lames" else "odoshi", chest, 0.0045)
        if m.detail == 0 and lames != "lames":
            for t in (1.0, 8.4):
                p = curve(np.array(line), t)
                m.loft([(p + Z * 0.003, X * 0.012, Y * 0.012, 0, chest), (p + Z * 0.013, X * 0.009, Y * 0.009, 1, chest)], "gold", 8, caps=(False, True))


def arms(m, lames="lames", big=1.0):
    """`big` is the size of the shoulder guards; 0 for none."""
    n = m.pick(20, 9, 4, 3)
    for side in ("r", "l"):
        a, b, c = REST["arm_" + side], REST["fore_" + side], REST["hand_" + side]
        s = 1 if side == "r" else -1
        up, low = b - a, c - b
        arm, fore, hand = "arm_" + side, "fore_" + side, "hand_" + side
        # A sleeve that is tucked into the armoured one at the elbow.
        sleeve = [
            limb_ring(b + low * 0.10, up, 0.044, 0.0, on(fore, arm, 0.10)),
            limb_ring(b + up * 0.02, up, 0.049, 0.10, on(arm, fore, 0.50)),
            limb_ring(a + up * 0.84, up, 0.055, 0.24, on(arm, fore, 0.18)),
            limb_ring(a + up * 0.55, up, 0.052, 0.48, on(arm)),
            limb_ring(a + up * 0.20, up, 0.057, 0.78, on(arm, "chest", 0.05)),
            limb_ring(a - up * 0.04 - X * s * 0.014, up, 0.059, 0.92, on(arm, "chest", 0.35)),
            limb_ring(a - up * 0.17 - X * s * 0.055, up, 0.040, 1.0, on("chest", arm, 0.2)),
        ]
        push = folds(17 + s, m.pick(0.0080, 0.005), across=4, down=0.6, bunch=((0.18, 0.12, 0.0050), (0.80, 0.14, 0.0025)))
        # From afar a monk's wide sleeves hide these.
        if big or m.detail < 2:
            garment(m, [sleeve[i] for i in m.pick(range(7), (0, 1, 3, 4, 6), (0, 3, 6), (0, 6))], "sleeve", n, m.pick(3, 1), push)
        guard = [
            limb_ring(c + low * 0.02, low, 0.0275, 0.0, on(fore, hand, 0.5), 1.15),
            limb_ring(b + low * 0.82, low, 0.0310, 0.18, on(fore), 1.1),
            limb_ring(b + low * 0.52, low, 0.0410, 0.48, on(fore)),
            limb_ring(b + low * 0.22, low, 0.0480, 0.78, on(fore)),
            limb_ring(b - low * 0.02, low, 0.0470, 1.0, on(fore, arm, 0.30)),
        ]
        garment(m, [guard[i] for i in m.pick(range(5), (0, 2, 4), (0, 4), (0, 4))], "splints", m.pick(18, 8, 4, 3), m.pick(2, 1))
        if m.detail < 2 and big:
            # Shoulder guards of lames that curve round the arm.
            rows = m.pick(3 if big == 1 else 6, 1 if big == 1 else 2)
            top, tall, wide = (1.392, 0.135, 0.92) if big == 1 else (1.402, 0.255, 1.02)
            for r in range(rows):

                def point(q, t, r=r):
                    f = (r + 1.2 * t) / rows
                    turn = (2 * q - 1) * wide * (0.92 + 0.10 * f)
                    out = (0.046 + 0.034 * min(f * 2.2, 1) + 0.016 * f) if big == 1 else (0.052 + 0.040 * min(f * 2.6, 1) + 0.030 * f)
                    out += 0.004 * t
                    return vec(s * (0.186 + 0.012 * f + math.cos(turn) * out), s * math.sin(turn) * (out + 0.022), top - tall * f)

                plate(m, point, 2, m.pick(8, 4), lames, on(arm, "chest", 0.45 - 0.15 * r / rows), 0.0035, (0, 0, 1, 1) if m.detail == 0 else (0, 1 - (r + 1) / rows, 1, 1 - r / rows))
            if m.detail == 0 and big > 1:
                # The plate they hang from, edged in gold, and its cords.
                def cap(q, t):
                    turn = (2 * q - 1) * wide * 0.92
                    out = 0.034 + 0.022 * t
                    return vec(s * (0.186 + math.cos(turn) * out), s * math.sin(turn) * (out + 0.022), top + 0.022 - 0.026 * t)

                plate(m, cap, 2, 8, "scabbard", on(arm, "chest", 0.5), 0.004)
                cordon(m, [cap(q, 0.0) for q in np.linspace(0, 1, 9)], 0.0036, "gold", on(arm, "chest", 0.5), 5)
                for y in (0.030, -0.030):
                    cordon(m, dense([vec(s * 0.226, y, 1.420), vec(s * 0.180, y * 1.2, 1.432), vec(s * 0.128, y * 1.4, 1.424)], 6), 0.0048, "cord", on("chest", arm, 0.4), 5)
        if m.detail == 2 and big > 1:
            # Two plates of colour at the shoulders are what one sees of a
            # samurai from afar.
            wing = lambda y, z, out: vec(s * (0.186 + out), y, z)
            m.sheet([[wing(-s * 0.10, 1.40, 0.055), wing(s * 0.10, 1.40, 0.055)], [wing(-s * 0.115, 1.15, 0.115), wing(s * 0.115, 1.15, 0.115)]], lames, on(arm, "chest", 0.4))
        if m.detail == 2:
            man_body.fist().blob(m, "hand", vec(0.02, 0, -0.03), [(c - Z * 0.10, X * 0.024, Y * 0.036, 0, on(hand)), (c, X * 0.024, Y * 0.030, 1, on(hand))], 3)
        elif m.detail < 2:
            man_body.fist().into(m, m.level, "hand", lambda p: on(hand), lambda p: c + p, mirror=s)
        if m.detail == 0:
            # A plate over the back of the hand, with a loop for the finger.
            def back(q, t):
                w = 0.030 + 0.012 * t - 0.012 * max(0, t - 0.75) * 4 * abs(2 * q - 1)
                return c + vec(s * (0.0255 + 0.006 * math.sin(math.pi * t) - 0.012 * (2 * q - 1) ** 2), s * (2 * q - 1) * w + 0.002, 0.004 - 0.058 * t)

            plate(m, back, 5, 6, "iron", on(hand), 0.003)
            cordon(m, dense([c + vec(s * 0.022, 0.030, -0.004), c + vec(-s * 0.004, 0.034, -0.006), c + vec(-s * 0.024, 0.0, -0.004), c + vec(-s * 0.004, -0.030, -0.004), c + vec(s * 0.022, -0.026, -0.004)], 10), 0.0034, "cord", on(hand), 4)


def beard(m, c):
    """A moustache and a tuft on the chin."""
    if m.detail > 1:
        return
    m.part, skin = BEARD, on("head")
    rng = np.random.default_rng(3)
    for s in (1, -1):
        for k in range(m.pick(5, 2)):
            a = c + vec(s * (0.003 + 0.0035 * k), 0.0945 - 0.0012 * k, -0.0385)
            lock(m, [a, a + vec(s * 0.013, -0.003, -0.0050 - 0.001 * k), a + vec(s * 0.024, -0.012, -0.0130 - 0.002 * k)], 0.0030, 0.0016, Y, skin, rng.uniform(0, 0.75))
    for k in range(m.pick(9, 3)):
        x = rng.uniform(-1, 1)
        a = c + vec(x * 0.012, 0.0850 - 0.004 * abs(x), -0.0800 - 0.004 * rng.random())
        lock(m, [a, a + vec(x * 0.002, 0.004, -0.014), a + vec(-x * 0.004, 0.0, -0.034 - 0.012 * rng.random())], m.pick(0.0050, 0.008), 0.0028, Y, skin, rng.uniform(0, 0.75))
    m.part = 0


def skull(m, masked=False):
    """Head and neck; returns the middle of the head."""
    c = REST["head"] + vec(0, 0.012, 0.085)
    if m.detail >= 2:
        skin = on("head")
        shape = [(-0.10, 0.045, 0.055, 0.0), (-0.055, 0.056, 0.070, 0.012), (0.03, 0.074, 0.092, 0.0), (0.100, 0.045, 0.060, -0.01)]
        man_body.head().blob(m, "face", vec(0.045, 0.06, -0.02), [(c + vec(0, y, z), X * a, Y * b, k / 3, skin) for k, (z, a, b, y) in enumerate(shape) if k in m.pick(0, 0, range(4), (0, 2))], m.pick(0, 0, 6, 4))
        if masked and m.detail == 2:
            man_body.mask().blob(m, "menpo", vec(0.045, 0.06, -0.03), [(c + vec(0, 0.022, z), X * a, Y * b, k, skin) for k, (z, a, b) in enumerate(((-0.105, 0.048, 0.062), (-0.012, 0.072, 0.078)))], 6)
        return c
    man_body.head().into(m, m.level, "face", lambda p: on("head", "chest", float(np.clip((-p[2] - 0.085) / 0.06, 0, 1))), lambda p: c + p)
    if masked and m.detail < 3:
        m.part = MASK if m.detail < 2 else 0
        man_body.mask().into(m, m.level, "menpo", lambda p: on("head"), lambda p: c + p)
        if m.detail < 2:
            # The throat guard below it, laced like the rest.
            for r in range(m.pick(3, 1)):
                step = m.pick(1, 3)

                def throat(q, t, r=r):
                    f = (r + 1.15 * t) * step
                    a = (2 * q - 1) * 1.25
                    return c + vec(-math.sin(a) * (0.066 + 0.013 * f), 0.018 + math.cos(a) * (0.066 + 0.012 * f), -0.094 - 0.021 * f)

                plate(m, throat, 2, m.pick(9, 4), "odoshi", on("head", "chest", 0.4), 0.003)
        m.part = 0
    return c


def hood(m, c, region, start, long, reach, skin=None):
    """A cloth that hangs around the back of the neck, `reach` degrees wide: it
    falls in pleats, and is slit twice so that he can turn his head."""
    skin = skin or on("head")
    panels, cols, rows = m.pick(3, 1), m.pick(11, 6), m.pick(8, 2)
    m.hang = lambda p: 0.9 * (c[2] + 0.02 - p[2]) / (long - 0.03)
    for k in range(panels):
        grid = []
        for r in range(rows):
            f = r / (rows - 1)
            line = []
            for q in np.linspace(0, 1, cols):
                # The panels lap over each other a little.
                a = math.radians(reach * ((k - 0.03 + 1.06 * q) / panels - 0.5)) - math.pi / 2
                pleat = 0.0075 * math.sin(a * 13 + k * 1.7) + 0.0030 * math.sin(a * 29 + k + 2.0 * f)
                out = start + 0.040 * f**1.4 + (pleat * smooth_step(f * 1.6) if m.detail == 0 else 0) + 0.0022 * (k % 2)
                hem = 0.007 * math.sin(a * 7 + k) if m.detail == 0 else 0
                line.append(c + vec(math.cos(a) * out, math.sin(a) * out * 1.10, 0.045 - (long + hem) * f))
            grid.append(line)
        m.sheet(grid, region, skin, thickness=0.003)
    m.hang = None


def smooth_step(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * (3 - 2 * x)


def jingasa(m):
    c = skull(m)
    skin = on("head")
    if m.detail < 3:
        headband(m, c, skin)
        cap(m, c, skin)
        beard(m, c)
    m.part = HAT if m.detail < 3 else 0
    # Jingasa: a low iron cone, curved a little, with a rolled rim.
    b = c + vec(0, -0.004, 0.050)
    if m.detail == 0:
        for s in (1, -1):
            # Cords that hold the hat, tied below the chin.
            cordon(m, dense([c + vec(s * 0.080, 0.012, 0.058), c + vec(s * 0.0700, 0.036, -0.020), c + vec(s * 0.0480, 0.054, -0.070), c + vec(s * 0.004, 0.072, -0.104)], 9), 0.0040, "cord", skin, 5)
            cordon(m, dense([c + vec(0, 0.074, -0.103), c + vec(s * 0.010, 0.082, -0.118), c + vec(s * 0.008, 0.082, -0.146)], 5), 0.0036, "cord", skin, 4)
        # A cloth under the hat that keeps sun and rain off the neck.
        hood(m, c, "hemp", 0.088, 0.200, 170)
    outer = [(0.2050, -0.002, 0.0), (0.2055, 0.002, 0.03), (0.196, 0.010, 0.08), (0.165, 0.034, 0.24), (0.125, 0.064, 0.44), (0.080, 0.096, 0.66), (0.038, 0.120, 0.84), (0.010, 0.131, 0.96), (0.001, 0.132, 1.0)]
    keep = m.pick(range(9), (0, 2, 4, 6, 8), (0, 8), (0, 8))
    n = m.pick(40, 16, 6, 5)
    m.loft([ring(b + Z * z, r, r, v, skin) for r, z, v in (outer[i] for i in keep)], "hat", n, turn=-math.pi / 2)
    inner = [(0.002, 0.112), (0.080, 0.084), (0.160, 0.028), (0.2045, -0.002)]
    m.loft([ring(b + Z * z, r, r, 0.62 - 0.05 * k, skin) for k, (r, z) in enumerate(inner) if k in m.pick(range(4), (0, 2, 3), (0, 3), (0, 3))], "hat", n)
    m.part = 0


def cap(m, c, skin):
    """An iron skullcap with a cloth behind, for those who could get one."""
    m.part = CAP
    b = c + vec(0, -0.006, 0.030)
    bowl = [(0.0, 0.0890, 0.1090), (0.012, 0.0880, 0.1075), (0.040, 0.0840, 0.1020), (0.066, 0.0700, 0.0850), (0.084, 0.0470, 0.0570), (0.093, 0.0200, 0.0240), (0.095, 0.002, 0.002)]
    m.loft([ring(b + Z * z, x, y, k / 6, skin) for k, (z, x, y) in enumerate(bowl) if k in m.pick(range(7), (0, 2, 3, 4, 6), (0, 3, 6))], "iron", m.pick(28, 12, 5), turn=-math.pi / 2)
    if m.detail < 2:
        m.loft([ring(b + Z * z, x, x + 0.020, k / 3, skin) for k, (z, x) in enumerate(((-0.006, 0.0870), (-0.004, 0.0930), (0.010, 0.0925), (0.013, 0.0870)))], "cord", m.pick(28, 12), turn=-math.pi / 2)
        hood(m, c, "hemp", 0.090, 0.180, 200)
    if m.detail == 0:
        for a in np.linspace(0, math.tau, 13)[:-1]:
            p = b + vec(math.cos(a) * 0.0870, math.sin(a) * 0.1065, 0.022)
            o = unit(vec(math.cos(a), math.sin(a), 0.15))
            m.tube(p, p + o * 0.004, 0.0040, 0.0020, "brass", 6, skin)
    m.part = 0


def cape(m):
    """Mino: a cape of rice straw against rain and snow, in shaggy layers."""
    m.part = CAPE
    m.hang = lambda p: 0.8 * (1.36 - p[2]) / 0.5
    skin = on("chest", "spine", 0.3)
    if m.detail >= 2:
        grid = [[vec(math.cos(a) * (0.12 + 0.18 * f), math.sin(a) * (0.10 + 0.13 * f), 1.42 - 0.55 * f) for a in np.radians(np.linspace(-230, 50, m.pick(0, 0, 5, 4)))] for f in (0, 1)]
        m.sheet(grid, "straw", skin)
        m.part, m.hang = 0, None
        return
    rng = np.random.default_rng(12)
    layers = m.pick(5, 2)
    for q in range(layers):
        f = q / max(layers - 1, 1)
        top, cols = 1.425 - 0.30 * f, m.pick(40, 15)
        spread = min(0.42 + f * 1.8, 1)
        line = []
        for r in range(m.pick(4, 2)):
            g = r / (m.pick(4, 2) - 1)
            row = []
            for k, a in enumerate(np.radians(np.linspace(-90 - 142, -90 + 142, cols))):
                sh = min(spread + g * 0.75 * (1 - spread) + g * 0.12, 1.2)
                ragged = (rng.uniform(-0.035, 0.035) if g == 1 else 0) + (0.010 * (k % 2) * g)
                row.append(vec(math.cos(a) * (0.262 * sh + 0.018 * f + 0.022 * g + 0.004 * (k % 2)), math.sin(a) * (0.182 * sh + 0.030 * f + 0.026 * g + 0.004 * (k % 2)), top - (0.215 + 0.03 * f) * g * (1.0 if m.detail == 0 else 1.5) + ragged))
            line.append(row)
        m.sheet(line, "straw", skin)
    m.part, m.hang = 0, None


def horo(m):
    """A cloak on a frame of bamboo that swells behind a bodyguard as he rides:
    nobody on the field could miss him."""
    n = m.pick(48, 18, 7, 5)
    shape = [(0.985, -0.170, 0.045, 0.030), (1.010, -0.215, 0.130, 0.075), (1.090, -0.315, 0.245, 0.165), (1.260, -0.405, 0.330, 0.245), (1.500, -0.430, 0.360, 0.275), (1.720, -0.390, 0.315, 0.250), (1.870, -0.305, 0.215, 0.180), (1.950, -0.225, 0.090, 0.085), (1.965, -0.200, 0.020, 0.020)]
    keep = m.pick(range(9), (0, 2, 3, 4, 5, 6, 8), (0, 2, 4, 6, 8), (0, 4, 8))
    ribs = 12

    def push(a, t):
        # Cloth sinks between the ribs and is gathered at both ends.
        full = math.sin(math.pi * min(max(t, 0), 1))
        return -0.020 * full * abs(math.sin(a * ribs / 2)) ** 0.6 * 0 + 0.022 * full * abs(math.sin(a * ribs / 2)) + 0.006 * (1 - full) * math.sin(a * 24) + 0.004 * math.sin(a * 5 + t * 9)

    garment(m, [ring(vec(0, y, z), x, d, 0.02 + 0.96 * k / 8, on("chest")) for k, (z, y, x, d) in enumerate(shape) if k in keep], "sleeve", n, m.pick(3, 1), push, caps=(True, True), turn=math.pi / 2, tiles=m.pick(4, 2, 1))
    if m.detail < 2:
        for s in (1, -1):
            cordon(m, dense([vec(s * 0.085, -0.19, 1.93), vec(s * 0.12, -0.06, 1.66), vec(s * 0.10, 0.050, 1.395)], m.pick(9, 3)), 0.0070, "cord", on("chest"), m.pick(6, 3))


def headband(m, c, skin, knot=True):
    """Hachimaki: a band in the clan's colour, tied behind, and the hair in a topknot."""
    m.part = HEADBAND
    n = m.pick(30, 12, 5)
    edge = [(0.0400, 0.0720, 0.0920), (0.0405, 0.0765, 0.0965), (0.0520, 0.0765, 0.0960), (0.0640, 0.0735, 0.0925), (0.0650, 0.0680, 0.0870)]
    wrap = lambda a, t: 0.0012 * math.sin(a * 9 + t * 5) + 0.0010 * math.sin(a * 4 + t * 11)
    garment(m, [ring(c + vec(0, -0.010 + 0.004 * k / 4, z), x, y, k / 4, skin, 0.10) for k, (z, x, y) in enumerate(edge) if k in m.pick(range(5), (0, 2, 4), (0, 4))], "sleeve", n, 1, wrap, turn=-math.pi / 2)
    if m.detail < 2:
        if knot:
            # Hair drawn together at the crown, folded forward and tied twice.
            knot = [c + vec(0, y, z) for y, z in ((-0.082, 0.078), (-0.078, 0.108), (-0.062, 0.126), (-0.036, 0.130), (-0.006, 0.124), (0.016, 0.114))]
            thick = (0.0200, 0.0105, 0.0120, 0.0135, 0.0125, 0.0040)
            rings = []
            for k, p in enumerate(knot):
                d = unit(knot[min(k + 1, 5)] - knot[max(k - 1, 0)])
                rings.append((p, X * thick[k] * 1.15, np.cross(d, X) * thick[k], k / 5, skin))
            m.loft(finer(rings, m.pick(2, 1)), "horse_hair", m.pick(12, 5), caps=(True, True))
            if m.detail == 0:
                for p, d, r in ((knot[1], unit(knot[2] - knot[0]), 0.0118),):
                    m.loft([(p + d * k * 0.004, X * r * 1.1, np.cross(d, X) * r, k, skin) for k in (-1, 1)], "string", 10)
        if m.detail == 0:
            m.hang = lambda p: 0.9 * (c[2] + 0.04 - p[2]) / 0.11
            for s in (1, -1):
                line = [c + vec(s * 0.010, -0.104, 0.052), c + vec(s * 0.022, -0.118, 0.030), c + vec(s * 0.030, -0.112, -0.020), c + vec(s * 0.040, -0.118, -0.066)]
                plate(m, lambda q, t, line=line: curve(np.array(line), t * 3) + X * (q - 0.5) * 0.022, 7, 3, "sleeve", skin, 0.002)
    m.part, m.hang = 0, None


def kabuto(m, horns, masked=True):
    """Helmet: `horns` is the size of the crest on its brow."""
    skin = on("head")
    c = skull(m, masked)
    n = m.pick(48, 18, 6, 5)
    b = c + vec(0, -0.008, 0.035)
    bowl = [(0.0, 0.1000, 0.1200), (0.018, 0.1010, 0.1205), (0.045, 0.0985, 0.1170), (0.072, 0.0890, 0.1050), (0.094, 0.0720, 0.0840), (0.109, 0.0490, 0.0560), (0.117, 0.0240, 0.0270), (0.119, 0.0020, 0.0020)]
    m.loft([ring(b + Z * z, x, y, k / 7, skin) for k, (z, x, y) in enumerate(bowl) if k in m.pick(range(8), (0, 2, 3, 4, 5, 7), (0, 3, 7), (0, 3, 7))], "kabuto", n, turn=-math.pi / 2)
    if m.detail == 0:
        # Raised ribs, and the gilt ring round the hole at the crown.
        for a in np.linspace(0, math.tau, 17)[:-1]:
            cordon(m, [b + vec(math.cos(a) * x * 1.004, math.sin(a) * y * 1.004, z) for z, x, y in bowl[1:7]], 0.0019, "kabuto", skin, 4)
        for z, r, h in ((0.114, 0.026, 0.004), (0.119, 0.018, 0.005), (0.125, 0.011, 0.006)):
            m.loft([ring(b + Z * z, r, r * 1.08, 0, skin), ring(b + Z * (z + h), r * 0.86, r * 0.93, 1, skin)], "gold", 14, caps=(False, True))
        cordon(m, [b + vec(math.sin(a) * 0.1025, math.cos(a) * 0.1220, 0.004) for a in np.linspace(-math.pi, math.pi, 41)], 0.0035, "gold", skin, 5)
    # Neck guard of laced lames, sweeping out over the shoulders.
    if m.detail < 2:
        rows = m.pick(5, 2)
        for r in range(rows):
            def guard(q, t, r=r):
                f = (r + 1.18 * t) / rows
                a = (2 * q - 1) * math.radians(118 - 5 * f)
                out = 0.103 + 0.082 * f ** 0.85 + 0.003 * t
                return c + vec(math.sin(a) * out, -0.004 - math.cos(a) * out * 1.12 - 0.010 * f, 0.036 - 0.165 * f)

            plate(m, guard, 2, m.pick(25, 9), "odoshi", on("head", "chest", 0.12 * r / rows), 0.0035)
    else:
        m.loft([ring(c + vec(0, -0.03, -0.12), 0.165, 0.175, 0.0, skin), ring(c + vec(0, -0.01, 0.04), 0.105, 0.122, 1.0, skin)], "odoshi", n)
    if m.detail < 2:
        # Peak over the eyes.
        def peak(q, t):
            a = (2 * q - 1) * 0.86
            return b + vec(-math.sin(a) * (0.099 + 0.012 * t), math.cos(a) * (0.120 + 0.034 * t * (1 - 0.35 * abs(2 * q - 1))), 0.006 - 0.018 * t - 0.004 * (2 * q - 1) ** 2)

        plate(m, peak, m.pick(4, 2), m.pick(13, 5), "kabuto", skin, 0.0045, (0.38, 0.2, 0.62, 0.5))
        if m.detail == 0:
            cordon(m, [peak(q, 1.0) for q in np.linspace(0, 1, 13)], 0.0028, "gold", skin, 4)
        for s in (1, -1):
            # The first lame turns back beside the face.
            def wing(q, t, s=s):
                a = 2.3 * q
                p = c + vec(s * (0.094 + 0.026 * math.sin(a)), 0.052 + 0.026 * (1 - math.cos(a)) * 0.9 - 0.012 * q, 0.030 - 0.062 * t)
                return p + vec(s * 0.010 * t, 0, 0)

            if s > 0:
                plate(m, lambda q, t: wing(1 - q, t), m.pick(3, 2), m.pick(7, 3), "leather", skin, 0.003)
            else:
                plate(m, wing, m.pick(3, 2), m.pick(7, 3), "leather", skin, 0.003)
            if m.detail == 0:
                p = wing(0.62, 0.45) + vec(s * 0.004, 0.006, 0)
                m.tube(p, p + vec(s * 0.003, 0.004, 0), 0.0105, 0.0095, "gold", 10, skin)
        if m.detail == 0:
            for s in (1, -1):
                cordon(m, dense([c + vec(s * 0.088, 0.018, 0.030), c + vec(s * 0.0780, 0.040, -0.035), c + vec(s * 0.0480, 0.068, -0.086), c + vec(0, 0.086, -0.104)], 9), 0.0048, "cord", skin, 5)
    # Kuwagata: two flat horns that curve up and outwards. The general always
    # wears his; other samurai may have another crest.
    root = b + vec(0, 0.126, 0.022)
    choice = horns <= 1 and m.detail < 2
    if choice:
        other_crests(m, root, skin)
    m.part = HORNS if choice else 0
    if horns > 1:
        # A mane of white yak hair, as great lords wore, falls over the neck guard.
        if m.detail < 2:
            rng = np.random.default_rng(8)
            for k in range(m.pick(120, 34)):
                a = math.radians(-90 + rng.uniform(-125, 125))
                h = rng.uniform(0.030, 0.100)
                r = float(np.interp(h, [z for z, *_ in bowl], [x for _, x, _ in bowl])) / 0.10
                p0 = b + vec(math.cos(a) * 0.100 * r, math.sin(a) * 0.120 * r, h)
                long = rng.uniform(0.17, 0.27)
                out = vec(math.cos(a), math.sin(a) * 1.1, 0)
                line = [p0, b + out * (0.118 + 0.01 * rng.random()) + Z * (h * 0.4 - 0.01), b + out * (0.150 + 0.02 * rng.random()) + Z * (-long * 0.45), b + out * (0.185 + 0.025 * rng.random()) + Z * (-long)]
                lock(m, line, m.pick(0.0125, 0.024), 0.0040, out, skin, rng.uniform(0, 0.75), "feather")
        else:
            m.loft([ring(c + vec(0, -0.04, -0.12), 0.19, 0.19, 0.0, skin), ring(c + vec(0, -0.02, 0.11), 0.09, 0.10, 1.0, skin)], "feather", n)
    steps = m.pick(11, 5, 1, 1)
    for s in (1, -1):
        rings = []
        for k in range(steps + 1):
            f = k / steps
            p = root + vec(s * (0.014 + 0.105 * math.sin(f * 1.9) * horns), 0.004 - 0.016 * f, 0.215 * f * horns)
            w = (0.0105 + 0.0100 * math.sin(math.pi * min(f * 1.05, 1)) ** 0.7) * horns * m.pick(1, 1.1, 1.7, 2.2) * (1 if f < 0.99 else 0.25)
            rings.append((p, X * w, -Y * 0.0022 * m.pick(1, 1.5, 3, 4), f, skin))
        m.loft(rings, "gold", 4, caps=(False, True))
    if m.detail == 0:
        m.loft([(root + vec(0, 0.003, 0.014), X * 0.024, Z * -0.014, 0, skin), (root + vec(0, 0.010, 0.014), X * 0.018, Z * -0.010, 1, skin)], "gold", 10, caps=(False, True))
    m.part = 0
    if horns > 1:
        m.tube(root + vec(0, 0.000, 0.040), root + vec(0, 0.008, 0.040), 0.038, 0.036, "gold", m.pick(20, 8, 5, 4), skin)


def haidate(m):
    """Aprons of splints over the thighs."""
    if m.detail >= 2:
        return
    m.hang = lambda p: 0.35 * (0.80 - p[2]) / 0.28
    for s, side in ((1, "r"), (-1, "l")):
        def point(q, t):
            a = (1 - 2 * q) * 1.30
            z = 0.850 - 0.325 * t
            wave = 0.004 * math.sin(a * 6 + t * 3) * t
            return vec(s * 0.094 + (0.114 - 0.012 * t + wave) * math.sin(-a) * -1, (0.122 - 0.012 * t + wave) * math.cos(a) - 0.002, z)

        plate(m, point, m.pick(9, 3), m.pick(13, 5), "splints", on("thigh_" + side), 0.007)
    m.hang = None


def surcoat(m):
    """Jinbaori: the general's sleeveless coat, open in front."""
    cols, rows = m.pick(33, 9, 5, 4), m.pick(12, 4, 2, 2)

    def point(q, t):
        a = math.radians(-90 + 130 - 260 * q)
        fold = (0.012 * math.sin(a * 7 + 1.2 * math.sin(t * 3)) + 0.006 * math.sin(a * 13)) * t if m.detail == 0 else 0
        sh = 0.55 + 0.45 * min(t * 5.5, 1)
        wide = 0.205 + 0.095 * t + fold
        return vec(math.cos(a) * wide * sh, math.sin(a) * (0.158 + 0.105 * t + fold) * (0.72 + 0.28 * min(t * 5.5, 1)), 1.432 - 0.040 * (1 - math.exp(-t * 9)) - 0.415 * t)

    grid = [[point(1 - c / (cols - 1), r / (rows - 1)) for c in range(cols)] for r in range(rows)]
    m.hang = lambda p: (1.25 - p[2]) / 0.27
    m.sheet(grid, "coat", on("chest", "spine", 0.3), thickness=0.006)
    m.hang = None


def flag(m, cloth="flag"):
    """Sashimono: a banner on a pole in a socket on the back, stretched by an
    arm along its top."""
    s = on("flag")
    base = REST["flag"]
    top, w, h = 2.42, 0.33, 0.62
    pole = vec(-0.05 if m.detail < 3 else 0, base[1], 0)
    # A joint at `BREAK` in soldier_model.wesl, where the pole may snap. Far
    # away the whole of it tilts.
    heights = m.pick((0.98, 1.625, 1.655, top), (0.98, 1.625, 1.655, top), (0.98, top))
    m.loft([(pole + Z * z, X * r, Y * r, (z - 0.98) / (top - 0.98), s) for z, r in zip(heights, np.interp(heights, (0.98, top), (0.0105, 0.0080)))], "wood", m.pick(9, 4, 3, 3), caps=(False, m.detail == 0))
    left = pole[0] + (0.012 if m.detail < 3 else -w / 2)
    if m.detail == 0:
        m.box(pole + vec(0, 0.02, 1.12), X * 0.022, Y * 0.022, Z * 0.05, "iron", on("chest"))
        m.box(pole + vec(0, 0.02, 1.33), X * 0.022, Y * 0.022, Z * 0.018, "iron", on("chest"))
        m.tube(pole + vec(-0.012, 0, top - 0.012), pole + vec(w + 0.022, 0, top - 0.012), 0.0060, 0.0052, "wood", 7, s)
        # Loops that hold the cloth.
        for z in np.linspace(top - 0.10, top - h, 6):
            m.loft([(pole + Z * (z + d), X * 0.0135, Y * 0.0135, k, s) for k, d in enumerate((-0.007, 0.007))], "string", 8)
    cols, rows = m.pick(15, 6, 3), m.pick(15, 5, 2)

    def cloth_at(q, t):
        # Held at the pole and the arm, free at the lower corner.
        free = q * t
        wave = 0.055 * math.sin(q * 4.6 + t * 2.2) * free + 0.020 * math.sin(q * 9 + t * 5) * free
        sag = 0.010 * math.sin(q * math.pi * 5) * (1 - t) * 0.5
        return vec(left + w * q * (1 - 0.05 * free), pole[1] - 0.004 - wave - 0.03 * free, top - 0.022 - abs(sag) - h * t + 0.018 * free * q)

    m.sheet([[cloth_at(c / (cols - 1), r / (rows - 1)) for c in range(cols)] for r in range(rows)], cloth, s, thickness=0.003)


def other_crests(m, root, skin):
    """A crescent moon lying on its back, a sun disc, antlers, and a tall cap."""
    m.part = ANTLERS
    for s in (1, -1):
        p = lambda x, y, z: root + vec(s * x, y, z)
        beam = [p(0.030, -0.03, 0.0), p(0.090, -0.05, 0.075), p(0.115, -0.04, 0.165), p(0.095, -0.01, 0.250)]
        for k in range(3):
            m.tube(beam[k], beam[k + 1], 0.0115 - 0.0025 * k, 0.0090 - 0.0025 * k, "leather", m.pick(6, 4), skin)
        for a, b in ((beam[1], p(0.075, 0.045, 0.125)), (beam[2], p(0.165, -0.01, 0.215)))[: m.pick(2, 1)]:
            m.tube(a, b, 0.0085, 0.0025, "leather", m.pick(5, 3), skin)
    m.part = TALL
    foot = root - vec(0, 0.142, 0.0)
    tall = [(0.0, 0.0, 0.114, 0.134), (0.075, -0.004, 0.098, 0.128), (0.165, -0.022, 0.060, 0.122), (0.255, -0.045, 0.028, 0.098), (0.300, -0.060, 0.008, 0.050)]
    m.loft([ring(foot + vec(0, y, z), w, d, k / 4, skin) for k, (z, y, w, d) in enumerate(tall) if k in m.pick(range(5), (0, 2, 3, 4))], "scabbard", m.pick(16, 8), caps=(False, True))
    m.tube(foot + vec(0, 0.112, 0.105), foot + vec(0, 0.124, 0.103), 0.030, 0.030, "gold", m.pick(12, 6), skin)
    m.part = CRESCENT
    steps, middle = m.pick(8, 5), root + vec(0, 0.0, 0.115)
    rings = []
    for k in range(steps + 1):
        a = math.radians(-90 - 118 + 236 * k / steps)
        out = vec(math.cos(a), 0, math.sin(a))
        w = m.pick(1, 1.1) * 0.020 * math.sin(math.pi * (0.06 + 0.88 * k / steps))
        rings.append((middle + out * 0.110, out * w, -Y * 0.003, k / steps, skin))
    m.loft(rings, "gold", 4, caps=(True, True))
    m.part = DISC
    c = root + vec(0, -0.002, 0.062)
    m.tube(c, c + vec(0, 0.006, 0), 0.058, 0.058, "gold", m.pick(14, 8), skin)
    m.part = 0


def sword(m, bone, hilt, d, length, sheath, bold=1.0):
    """A curved sword from its guard along d, with the hilt the other way."""
    d, up = unit(d), unit(vec(0, 0.25, 1))
    up = unit(up - d * np.dot(up, d))
    side = np.cross(d, up)
    steps = m.pick(12, 4, 1, 1)
    w, t = (0.017, 0.011) if sheath else (0.015, 0.004)
    w, t = w * bold, t * bold
    rings = []
    for k in range(steps + 1):
        f = k / steps
        c = hilt + d * length * f + up * (0.045 * length * 4 * f * (f - 1))
        r = 1.0 if f < 1 else 0.55
        rings.append((c, side * t * r, -up * w * r, 1 - f, on(bone)))
    m.loft(rings[::-1], "scabbard" if sheath else "steel", m.pick(9 if sheath else 6, 4, 3), caps=(True, True))
    m.tube(hilt, hilt - d * 0.22, 0.014, 0.013, "hilt", m.pick(9, 4, 3), on(bone), flat=0.75)
    if m.detail == 0:
        m.tube(hilt - d * 0.004, hilt + d * 0.004, 0.036, 0.036, "iron", 18, on(bone))


def gear(m, weapon):
    if m.detail >= 2:
        return
    if weapon != "katana":
        sword(m, "hips", vec(-0.150, 0.150, 1.02), vec(-0.10, -1, -0.34), 0.62, True)
    if m.detail == 0:
        sword(m, "hips", vec(-0.110, 0.165, 1.00), vec(-0.20, -1, -0.18), 0.38, True)
        # Ration bag tied at the back.
        c = vec(0.07, -0.150, 0.985)
        m.loft([ring(c + Z * z, r, r * 0.8, v, on("hips")) for z, r, v in ((-0.055, 0.02, 0.0), (-0.03, 0.05, 0.3), (0.01, 0.052, 0.6), (0.04, 0.02, 1.0))], "straw", 8, caps=(True, True))
    if weapon == "yumi":
        # Quiver on the right hip, feathers showing.
        a, b = vec(0.205, 0.04, 0.80), vec(0.170, -0.17, 1.24)
        m.tube(a, b, 0.040, 0.048, "scabbard", m.pick(8, 5), on("hips"), flat=0.7)
        for k in range(m.pick(6, 2)):
            o = vec(0.012 * (k % 3 - 1), 0.014 * (k // 3) - 0.007, 0)
            e = b + unit(b - a) * 0.20 + o * 2.5
            m.tube(b + o, e, 0.004, 0.004, "wood", 3, on("hips"), caps=(False, False))
            m.tube(b + o + (e - b - o) * 0.35, e, 0.017, 0.015, "feather", 3, on("hips"), flat=0.3)
    if weapon == "teppo" and m.detail == 0:
        m.tube(vec(0.165, 0.09, 0.90), vec(0.150, 0.075, 1.02), 0.036, 0.018, "wood", 8, on("hips"))
        for k in range(5):
            a = vec(-0.12 + 0.055 * k, 0.150, 1.27 - 0.045 * k)
            m.tube(a, a - Z * 0.055, 0.012, 0.012, "wood", 5, on("chest"))


def weapon(m, kind, long=3.85):
    """Modelled along +z around its own origin, front towards +y."""
    w = on("weapon")
    n = m.pick(10, 5, 3, 3)
    if kind == "yari":
        # Origin at the butt.
        m.tube(vec(0, 0, 0), Z * long, *m.pick((0.017, 0.013), (0.018, 0.015), (0.020, 0.017), (0.022, 0.019)), "shaft", n, w, caps=(m.detail < 2, False))
        blade = [(0.0, 0.016, 0.016), (0.05, 0.020, 0.010), (0.17, 0.018, 0.009), (0.29, 0.003, 0.003)]
        m.loft([(Z * (long + z), X * a, Y * b, k / 3, w) for k, (z, a, b) in enumerate(blade)][:: m.pick(1, 1, 3, 3)], "steel", 4, caps=(False, False))
        if m.detail == 0:
            m.tube(Z * (long - 0.11), Z * (long + 0.01), 0.020, 0.019, "iron", 6, w)
            m.tube(vec(0, 0, 0), Z * 0.07, 0.019, 0.020, "iron", 6, w)
    elif kind == "naginata":
        # Origin at the butt; the edge faces +y.
        m.tube(vec(0, 0, 0), Z * 1.75, *m.pick((0.017, 0.016), (0.018, 0.017), (0.021, 0.020), (0.024, 0.022)), "shaft", n, w, caps=(m.detail < 2, False))
        blade = [(1.70, 0.0, 0.021), (1.92, 0.012, 0.022), (2.14, -0.012, 0.030), (2.32, -0.075, 0.004)]
        m.loft([(Z * z + Y * y, X * 0.006, Y * b, k / 3, w) for k, (z, y, b) in enumerate(blade)][:: m.pick(1, 1, 3, 3)], "steel", 4, caps=(True, True))
        if m.detail == 0:
            m.tube(Z * 1.66, Z * 1.76, 0.022, 0.024, "gold", 8, w)
    elif kind == "katana":
        # Origin at the guard.
        sword(m, "weapon", vec(0, 0, 0), Z, 0.78, False, m.pick(1, 1.1, 1.6, 2.0))
    elif kind == "yumi":
        # Origin at the grip, a third of the way up. The belly faces -y, the
        # string's side.
        tips = bow_points(m.pick(12, 7, 4, 3))
        r = [(0.013 + 0.004 * math.sin(math.pi * k / (len(tips) - 1))) * m.pick(1, 1.1, 1.3, 1.5) for k in range(len(tips))]
        rings = []
        for k, p in enumerate(tips):
            d = unit(tips[min(k + 1, len(tips) - 1)] - tips[max(k - 1, 0)])
            rings.append((p, X * r[k], np.cross(d, X) * r[k] * 0.75, k / (len(tips) - 1), w))
        m.loft(rings, "bow", m.pick(6, 4, 3), caps=(True, True))
        if m.detail < 3:
            nock = vec(0, 0, 0)
            for end in (tips[0], tips[-1]):
                # Each side has points of its own: Blender drops a second face on the same ones.
                for s in (1, -1):
                    a = m.vertex(end + X * s * 0.003, m.uv("string", 0, 0), w)
                    b = m.vertex(end - X * s * 0.003, m.uv("string", 1, 0), w)
                    c = m.vertex(nock - X * s * 0.003, m.uv("string", 1, 1), on("nock"))
                    d = m.vertex(nock + X * s * 0.003, m.uv("string", 0, 1), on("nock"))
                    m.faces.append((a, b, c, d))
    else:
        # Origin at the trigger; the barrel points along +z, sights towards +y.
        m.tube(vec(0, 0.012, 0.06), vec(0, 0.012, 1.02), 0.015, 0.013, "iron", m.pick(8, 5, 3, 3), w, caps=(m.detail < 2, True))
        m.tube(vec(0, -0.010, -0.02), vec(0, -0.006, 0.90), 0.019, 0.013, "wood", n, w, caps=(m.detail < 2, True))
        stock = [(vec(0, -0.010, 0.02), 0.020, 0.024), (vec(0, -0.040, -0.12), 0.017, 0.026), (vec(0, -0.075, -0.24), 0.018, 0.030)]
        m.loft([(c, X * a, unit(vec(0, 1, -0.25)) * b, k / 2, w) for k, (c, a, b) in enumerate(stock)][:: m.pick(-1, -1, -2, -2)], "wood", n, caps=(True, False))
        if m.detail == 0:
            m.box(vec(0.022, 0.0, 0.05), Z * 0.055, X * 0.003, Y * 0.014, "brass", w)
            m.tube(vec(0.024, 0.0, 0.03), vec(0.024, 0.050, 0.075), 0.004, 0.003, "brass", 4, w)
            m.box(vec(0, 0.030, 0.98), X * 0.003, Y * 0.005, Z * 0.008, "iron", w)
            m.box(vec(0, 0.030, 0.18), X * 0.006, Y * 0.004, Z * 0.008, "iron", w)
    # Hand-to-hand, archers and gunners draw their sword.
    if kind in ("yumi", "teppo") and m.detail < 3:
        sword(m, "blade", vec(0, 0, 0.0), Z, 0.66, False)
    p = on("prop")
    if kind == "yumi" and m.detail < 2:
        # An arrow, nock at the origin.
        m.tube(vec(0, 0, 0), Z * 0.86, 0.005, 0.005, "wood", m.pick(5, 3), p, caps=(False, False))
        m.tube(Z * 0.86, Z * 0.92, 0.009, 0.001, "steel", 4, p)
        for k in range(m.pick(3, 1)):
            a = math.tau * k / 3
            out = vec(math.cos(a), math.sin(a), 0)
            m.box(Z * 0.09 + out * 0.012, out * 0.010, np.cross(Z, out) * 0.001, Z * 0.06, "feather", p)
    if kind == "teppo" and m.detail < 2:
        m.tube(vec(0, 0, 0), Z * 0.95, 0.005, 0.006, "wood", 4, p)


def bow_points(n):
    """The bow at rest, strung: tips behind the grip by the brace height."""
    out = []
    for k in range(n):
        z = -0.72 + 2.14 * k / (n - 1)
        t = (z - (-0.72)) / 2.14
        # Two bends with the grip between them; the ends curve forward again.
        y = -0.150 + 0.155 * math.sin(math.pi * t) ** 0.8 + 0.018 * math.cos(math.tau * 1.5 * t + 0.4)
        out.append(vec(0, y, z))
    grip = np.interp(0, [p[2] for p in out], [p[1] for p in out])
    return [p - Y * grip for p in out]


def robe(m):
    """The skirts and wide sleeves of a monk's robe."""
    n, rows = m.pick(40, 16, 7, 5), m.pick(9, 4, 2, 2)
    push = folds(31, m.pick(0.020, 0.014), across=9, down=0.3)
    m.hang = lambda p: 0.9 * (0.92 - p[2]) / 0.38

    def row(f, inside=0.0):
        """Around the body, f from 0 at the waist to 1 at the hem."""
        line = []
        for i in range(n + 1):
            a = i / n * math.tau - math.pi / 2
            out = 1 + (push(a, f) * f / 0.2 if m.detail < 2 else 0)
            p = vec(math.cos(a) * ((0.172 + 0.085 * f**0.8) * out - inside), 0.004 + math.sin(a) * ((0.142 + 0.105 * f**0.8) * out - inside), 1.0 - 0.46 * f)
            # Each side goes with its leg, the middle with the hips.
            leg = "thigh_r" if p[0] > 0 else "thigh_l"
            line.append(m.vertex(p, m.uv("robe", i / n, 1 - f), on("hips", leg, min(f / 0.45, 1) * min(abs(p[0]) / 0.07, 1))))
        return line

    up = np.linspace(1, 0, rows)
    # Its lining shows when he runs or falls.
    sides = [[row(f) for f in up]] + ([[row(f, 0.006) for f in up[: m.pick(6, 3)][::-1]]] if m.detail < 2 else [])
    for grid in sides:
        for below, above in zip(grid, grid[1:]):
            for i in range(n):
                m.faces.append((below[i], below[i + 1], above[i + 1], above[i]))
    m.hang = None
    for side, s in (("r", 1), ("l", -1)):
        a, b, c = REST["arm_" + side], REST["fore_" + side], REST["hand_" + side]
        up, low = b - a, c - b
        arm, fore = "arm_" + side, "fore_" + side
        # Hangs a little behind and below the arm.
        back = vec(0, -0.022, 0)
        sleeve = [
            limb_ring(b + low * 0.10 + back, low, 0.070, 0.10, on(fore, arm, 0.35)),
            limb_ring(b + low * 0.50 + back * 1.5, low, 0.094, 0.05, on(fore), 1.2),
            limb_ring(b + low * 0.52 + back * 1.5, low, 0.102, 0.0, on(fore), 1.2),
            limb_ring(b + low * 0.20 + back, low, 0.090, 0.25, on(fore, arm, 0.20), 1.15),
            limb_ring(b - low * 0.06 + back * 0.6, up, 0.080, 0.42, on(arm, fore, 0.45), 1.1),
            limb_ring(a + up * 0.55, up, 0.073, 0.62, on(arm)),
            limb_ring(a + up * 0.18, up, 0.072, 0.82, on(arm, "chest", 0.08)),
            limb_ring(a - up * 0.10 - X * s * 0.020, up, 0.062, 0.93, on(arm, "chest", 0.40)),
            limb_ring(a - up * 0.24 - X * s * 0.070, up, 0.036, 1.0, on("chest", arm, 0.2)),
        ]
        garment(m, [sleeve[i] for i in m.pick(range(9), (0, 1, 2, 4, 6, 7, 8), (2, 5, 8), (2, 8))], "robe", m.pick(22, 10, 5, 3), m.pick(2, 1), folds(23 + s, m.pick(0.010, 0.007)))


def stole(m):
    """Kesa: a band of cloth edged with gold, from the left shoulder to the right hip and back."""
    if m.detail >= 3:
        return
    # Over the shoulder from behind, down across the chest and round under the right arm.
    turns = np.linspace(0.55, -math.pi - 0.55, m.pick(31, 13, 7))
    line = [trunk(a, 1.075 + 0.285 * abs((a + math.pi / 2) / (math.pi / 2 + 0.55)) ** 1.15, 0.020) for a in turns]
    line = [vec(-0.108, -0.045, 1.440), vec(-0.112, 0.025, 1.440), *line, vec(-0.108, -0.045, 1.440)]
    dirs = [unit(line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)]) for k in range(len(line))]
    wide = 0.105

    def band(q, t):
        k = round(q * (len(line) - 1))
        p = line[k]
        out = unit(vec(p[0], p[1], 0.0) if p[2] < 1.40 else Z)
        across = unit(np.cross(out, dirs[k]))
        return p + across * (0.5 - t) * wide * (0.75 if p[2] >= 1.40 else 1.0) + out * 0.004 * math.sin(t * math.pi * 3)

    plate(m, band, m.pick(5, 3, 2), len(line), "sleeve", lambda p: on("spine", "chest", float(np.clip((p[2] - 1.02) / 0.14, 0, 1))), 0.005, (0, 0.35, 1, 0.55))
    if m.detail < 2:
        for t in (0.0, 1.0):
            cordon(m, [band(k / (len(line) - 1), t) for k in range(len(line))], m.pick(0.0045, 0.006), "gold", on("chest", "spine", 0.3), m.pick(5, 3))


def cowl(m):
    """Kato: a white cloth wound about the head and the lower face, its ends
    spread over the shoulders. Some go with a shaven head and a headband."""
    # From afar everybody wears it, and it hides the whole head.
    c = skull(m) if m.detail < 2 else REST["head"] + vec(0, 0.012, 0.085)
    skin = on("head")
    if m.detail < 2:
        headband(m, c, skin, knot=False)
        m.part = COWL
    n = m.pick(36, 14, 6, 5)
    wrap = folds(57, m.pick(0.0050, 0.004), across=6, down=2.0)
    low = on("head", "chest", 0.55)
    below = [
        (-0.190, -0.012, 0.185, 0.150, 0.00, on("chest", "head", 0.10)),
        (-0.160, -0.012, 0.158, 0.140, 0.12, on("chest", "head", 0.25)),
        (-0.125, -0.004, 0.106, 0.118, 0.26, low),
        (-0.085, 0.006, 0.086, 0.112, 0.38, skin),
        (-0.040, 0.004, 0.088, 0.112, 0.50, skin),
        (-0.018, 0.002, 0.089, 0.110, 0.55, skin),
    ]
    above = [
        (0.022, -0.004, 0.090, 0.108, 0.64, skin),
        (0.060, -0.006, 0.088, 0.105, 0.74, skin),
        (0.095, -0.008, 0.070, 0.084, 0.84, skin),
        (0.116, -0.010, 0.040, 0.050, 0.93, skin),
        (0.124, -0.010, 0.002, 0.002, 1.00, skin),
    ]
    rounds = lambda part: [ring(c + vec(0, y, z), x, d, v, sk) for z, y, x, d, v, sk in part]
    if m.detail >= 2:
        # A polygon with few corners must be wider to hold the head.
        rings = rounds([below[0], below[3], above[1], above[2], above[4]] if m.detail == 2 else [below[0], above[1], above[4]])
        garment(m, [(at + Z * (0.012 * (v == 1)), x * 1.18, y * 1.18, v, sk) for at, x, y, v, sk in rings], "cowl", n, 1, turn=-math.pi / 2)
        return
    garment(m, rounds([below[i] for i in m.pick(range(6), (0, 2, 3, 5))]), "cowl", n, m.pick(2, 1), wrap, turn=-math.pi / 2)
    garment(m, rounds([above[i] for i in m.pick(range(5), (0, 1, 2, 4))]), "cowl", n, m.pick(2, 1), wrap, turn=-math.pi / 2)

    def sides(q, t):
        # Between the two, open over the eyes.
        a = -math.pi / 2 + (q - 0.5) * math.radians(266)
        z = 0.027 - 0.050 * t
        return c + vec(math.cos(a) * 0.0905, -0.002 + math.sin(a) * 0.1105, z)

    plate(m, sides, m.pick(4, 2), m.pick(27, 11), "cowl", skin, 0.004, (0.1, 0.5, 0.9, 0.7))
    if m.detail == 0:
        # Two turns of cloth over the brow.
        for z in (0.034, 0.052):
            cordon(m, [c + vec(math.cos(a) * 0.0915, -0.005 + math.sin(a) * 0.110, z + 0.004 * math.sin(a * 2)) for a in np.linspace(0, math.tau, 31)], 0.0060, "cowl", skin, 6, 1.4)
    m.part = 0


def build(name, level):
    moves, rank = MODELS[name]
    kind = moves.removeprefix("cav_")
    m = Shape(level)
    if rank == "monk":
        m.instead = {"sleeve": "robe", "hemp": "cowl", "splints": "cowl"}
    elif rank != "ashigaru" and m.detail >= 2:
        # Without the aprons of `haidate`, but as dark as with them.
        m.instead = {"hemp": "splints"}
    legs(m)
    if rank == "monk":
        torso(m)
        arms(m, big=0)
        m.instead = {}
        robe(m)
        stole(m)
        cowl(m)
        cape(m)
        weapon(m, kind)
    elif rank == "ashigaru":
        skirt(m)
        torso(m)
        arms(m)
        jingasa(m)
        cape(m)
        flag(m)
        weapon(m, kind)
    else:
        m.instead = {}
        haidate(m)
        skirt(m, "odoshi", 0.04)
        torso(m, "laced", "odoshi")
        arms(m, "odoshi", 1.75)
        # The general shows his face.
        kabuto(m, 1.45 if rank == "general" else 0.8, rank != "general")
        if rank == "hatamoto":
            horo(m)
        else:
            flag(m, "gold_flag" if rank == "general" else "samurai_flag")
        weapon(m, kind, 2.75)
        if rank != "hatamoto":
            m.part = 0 if rank == "general" else COAT
            surcoat(m)
            m.part = 0
    gear(m, kind)
    if moves != kind:
        horse(m, rank != "samurai", kind != "yumi")
    return m
