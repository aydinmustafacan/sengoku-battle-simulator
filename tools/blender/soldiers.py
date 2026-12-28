"""Soldiers of about 1575.

Ashigaru, the common foot soldier: conical iron hat (jingasa), plate cuirass
with a skirt of lames (okegawa-do, kusazuri), armoured sleeves and shins (kote,
suneate), straw sandals and a flag on the back (sashimono). Samurai: a ribbed
helmet with neck guard and crest (kabuto, shikoro, maedate), an iron half mask,
laced armour with large shoulder plates (sode) and thigh guards (haidate).
The shapes are a little bolder than life, so that they read from far away."""
import math

import numpy as np

from atlas import face_u
from shapes import Shape, unit, vec
from horse import horse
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
}


# Headgear in the model of which each man wears one; the game picks. Ashigaru:
# hat, headband or iron cap. Samurai: horns, crescent, sun disc or antlers on
# the helmet, or one shaped like a tall court cap.
HAT, HEADBAND, CAP = 1, 2, 3
HORNS, CRESCENT, DISC, ANTLERS, TALL = 1, 2, 3, 4, 5
# What some have besides: a beard, a straw cape in rain and snow, a surcoat.
BEARD, CAPE, COAT = 7, 8, 10


def ring(c, rx, ry, v, skin=None, tilt=0.0):
    """Horizontal ellipse, tilted about x."""
    y = vec(0, math.cos(tilt), math.sin(tilt))
    return (c, X * rx, y * ry, v) + ((skin,) if skin else ())


def limb_ring(c, d, r, v, skin, flat=1.0):
    """Ellipse square to a limb that runs downwards along d."""
    d = unit(-d)
    x = unit(X - d * np.dot(X, d))
    return (c, x * r, np.cross(d, x) * r * flat, v, skin)


def legs(m):
    n = m.pick(12, 7, 4, 3)
    for s, side in ((1, "r"), (-1, "l")):
        hip, knee, foot = REST["thigh_" + side], REST["shin_" + side], REST["foot_" + side]
        thigh, shin, ankle = "thigh_" + side, "shin_" + side, "foot_" + side
        down, lower = knee - hip, foot - knee
        at = lambda t: hip + down * t
        cloth = [
            limb_ring(at(1.12), down, 0.066, 0.0, on(shin)),
            limb_ring(at(1.05), down, 0.092, 0.06, on(thigh, shin, 0.75)),
            limb_ring(at(0.97), down, 0.100, 0.15, on(thigh, shin, 0.45)),
            limb_ring(at(0.80), down, 0.096, 0.35, on(thigh, shin, 0.08)),
            limb_ring(at(0.45), down, 0.108, 0.65, on(thigh)),
            limb_ring(at(0.05), down, 0.112, 0.92, on(thigh, "hips", 0.45)),
            limb_ring(at(-0.12), down, 0.090, 1.0, on("hips")),
        ]
        guard = [
            limb_ring(foot + lower * 0.06, lower, 0.046, 0.0, on(ankle, shin, 0.5)),
            limb_ring(knee + lower * 0.86, lower, 0.044, 0.1, on(shin)),
            limb_ring(knee + lower * 0.60, lower, 0.055, 0.4, on(shin)),
            limb_ring(knee + lower * 0.30, lower, 0.062, 0.75, on(shin)),
            limb_ring(knee + lower * 0.06, lower, 0.060, 1.0, on(shin)),
        ]
        m.loft([cloth[i] for i in m.pick(range(7), (0, 2, 4, 6), (0, 4, 6), (0, 6))], "hemp", n)
        m.loft([guard[i] for i in m.pick(range(5), (0, 2, 4), (0, 4), (0, 4))], "splints", n)
        # Foot in a straw sandal, sole at z = 0.
        f = foot * vec(1, 1, 0)
        toes = [(-0.075, 0.030, 0.045), (-0.02, 0.040, 0.085), (0.06, 0.044, 0.060), (0.13, 0.046, 0.040), (0.175, 0.030, 0.026)]
        rings = [
            (f + vec(s * 0.004, y, h / 2), -X * w, Z * h / 2, k / 4, on(ankle)) for k, (y, w, h) in enumerate(toes)
        ]
        m.loft([rings[i] for i in m.pick(range(5), (0, 1, 3, 4), (0, 4), (0, 4))], "straw", m.pick(8, 6, 4, 3), caps=(True, True), turn=math.pi / 4)


def skirt(m, lames="lames", long=0.0):
    """Kusazuri: panels of laced lames that hang from the cuirass."""
    if m.detail >= 2:
        n = m.pick(0, 0, 6, 4)
        top, low = ring(vec(0, 0, 1.0), 0.165, 0.125, 1.0, on("hips")), ring(vec(0, 0.01, 0.74), 0.225, 0.185, 0.0, on("hips"))
        m.loft([low, top], lames, n)
        return
    panels = 7
    for k in range(panels):
        a = math.tau * (k + 0.5) / panels + math.pi / 2
        out = vec(math.cos(a), math.sin(a), 0)
        side = vec(-math.sin(a), math.cos(a), 0)
        # Panels in front and behind move with the leg below them.
        leg = "thigh_r" if out[0] > 0.12 else "thigh_l" if out[0] < -0.12 else "hips"
        rows = m.pick(4, 2)
        for r in range(rows):
            t0, t1 = r / rows, (r + 1.12) / rows
            at = lambda t: vec(out[0] * (0.165 + 0.065 * t), out[1] * (0.125 + 0.060 * t), 1.01 - (0.27 + long) * t)
            hi, lo = at(t0), at(t1) + out * 0.006
            half = side * (0.062 + 0.030 * (t0 + t1) / 2)
            mid, z = (hi + lo) / 2, (hi - lo) / 2
            face = unit(np.cross(side, z)) * 0.005
            if np.dot(face, out) < 0:
                face = -face
            m.box(mid, -half, face, z, lames, on("hips", leg, 0.55 * (t0 + t1) / 2), uv=(0, 1 - (r + 1) / rows, 1, 1 - r / rows))


def torso(m, plate="cuirass", lames="lames"):
    n = m.pick(20, 10, 6, 4)
    turn = math.pi / 2  # the seam of the texture runs down the back... of -y
    waist = [
        ring(vec(0, 0, 0.86), 0.150, 0.115, 0.0, on("hips")),
        ring(vec(0, 0, 1.00), 0.150, 0.112, 1.0, on("hips", "spine", 0.5)),
    ]
    if m.detail < 2:
        m.loft(waist, "hemp", n)
    do = [
        ring(vec(0, 0, 0.965), 0.166, 0.126, 0.00, on("hips", "spine", 0.5)),
        ring(vec(0, 0, 1.03), 0.160, 0.124, 0.12, on("spine")),
        ring(vec(0, 0.006, 1.12), 0.178, 0.138, 0.32, on("spine", "chest", 0.5)),
        ring(vec(0, 0.010, 1.22), 0.193, 0.146, 0.55, on("chest")),
        ring(vec(0, 0.006, 1.31), 0.188, 0.138, 0.78, on("chest")),
        ring(vec(0, 0.0, 1.375), 0.150, 0.108, 0.94, on("chest")),
        ring(vec(0, 0.0, 1.395), 0.085, 0.075, 1.00, on("chest")),
    ]
    # Centre the texture on the chest: u = 0.5 faces forward.
    m.loft([do[i] for i in m.pick(range(7), (0, 1, 3, 4, 5, 6), (0, 3, 5), (0, 3, 5))], plate, n, caps=(False, m.detail >= 2), turn=-turn)
    if m.detail == 0:
        # Sash, and straps over the shoulders.
        m.loft([ring(vec(0, 0, 0.985), 0.174, 0.134, 0.0, on("hips", "spine", 0.5)), ring(vec(0, 0, 1.025), 0.172, 0.133, 1.0, on("spine"))], "cord", 16)
        for s in (1, -1):
            for y in (0.075, -0.075):
                m.box(vec(s * 0.115, y, 1.365), X * 0.026, unit(vec(0, 1, -0.55 * np.sign(y))) * 0.045, unit(vec(0, 0.55 * np.sign(y), 1)) * 0.012, lames, on("chest"), uv=(0, 0.3, 1, 0.5))


def arms(m, lames="lames", big=1.0):
    n = m.pick(10, 6, 4, 3)
    for side in ("r", "l"):
        a, b, c = REST["arm_" + side], REST["fore_" + side], REST["hand_" + side]
        s = 1 if side == "r" else -1
        up, low = b - a, c - b
        arm, fore, hand = "arm_" + side, "fore_" + side, "hand_" + side
        sleeve = [
            limb_ring(b + up * 0.10, up, 0.058, 0.0, on(arm, fore, 0.6)),
            limb_ring(a + up * 0.92, up, 0.076, 0.12, on(arm, fore, 0.35)),
            limb_ring(a + up * 0.60, up, 0.078, 0.45, on(arm)),
            limb_ring(a + up * 0.18, up, 0.078, 0.8, on(arm)),
            limb_ring(a - up * 0.08 - X * s * 0.015, up, 0.066, 0.93, on(arm, "chest", 0.4)),
            limb_ring(a - up * 0.20 - X * s * 0.05, up, 0.030, 1.0, on("chest")),
        ]
        guard = [
            limb_ring(c + low * 0.04, low, 0.034, 0.0, on(fore, hand, 0.5)),
            limb_ring(b + low * 0.70, low, 0.043, 0.35, on(fore)),
            limb_ring(b + low * 0.30, low, 0.052, 0.7, on(fore)),
            limb_ring(b - low * 0.05, low, 0.052, 1.0, on(fore, arm, 0.35)),
        ]
        m.loft([sleeve[i] for i in m.pick(range(6), (0, 1, 3, 5), (0, 3, 5), (0, 5))], "sleeve", n)
        m.loft([guard[i] for i in m.pick(range(4), (0, 2, 3), (0, 3), (0, 3))], "splints", n)
        if m.detail < 2:
            # A shoulder plate of lames, laced in the clan's colour.
            for r in range(m.pick(3 if big == 1 else 5, 1)):
                rows = m.pick(3 if big == 1 else 5, 1)
                z0, z1 = 1.395 - 0.150 * big * r / rows, 1.395 - 0.150 * big * (r + 1.15) / rows
                bulge = 0.262 + 0.022 * (r + 1) / rows if big == 1 else 0.290 + 0.050 * (r + 1) / rows
                mid = vec(s * bulge, 0, (z0 + z1) / 2)
                lean = unit(vec(-s * 0.28, 0, 1)) * (z0 - z1) / 2
                m.box(mid, -Y * s * 0.082 * (1 + big) / 2, vec(s * 0.006, 0, 0), lean, lames, on(arm, "chest", 0.35), uv=(0, 1 - (r + 1) / rows, 1, 1 - r / rows))
        # A fist, thumb inwards.
        d = unit(low)
        if m.detail == 0:
            fist(m, c, s, on(hand))
        elif m.detail < 3:
            m.loft(
                [limb_ring(c + d * t, d, r, v, on(hand), 1.25) for t, r, v in ((0.105, 0.022, 0.0), (0.075, 0.036, 0.2), (0.03, 0.036, 0.5), (0.0, 0.026, 0.9))][:: m.pick(1, 1, 3)],
                "hand", m.pick(8, 5, 3), caps=(True, False),
            )


def fist(m, c, s, skin):
    """A hand closed around a shaft that runs forward through it. The hand hangs
    down at rest; `s` is the outer side, where the knuckles are."""
    at = lambda out, ahead, down: c + vec(s * out, ahead, -down)
    # The back of the hand, from the wrist to the knuckles.
    m.loft([(at(0.0, 0.0, -0.012), X * 0.022, Y * 0.026, 0.0), (at(0.008, 0.002, 0.030), X * 0.018, Y * 0.036, 0.4), (at(0.018, 0.002, 0.058), X * 0.013, Y * 0.039, 0.8)][::-1], "hand", 8, skin, caps=(True, False))
    for k in range(4):
        # From the forefinger, in front, to the little finger.
        y, r, long = 0.031 - 0.0195 * k, (0.0100, 0.0105, 0.0100, 0.0088)[k], (0.96, 1.0, 0.97, 0.86)[k]
        line = [at(0.021, y, 0.052), at(0.020, y, 0.052 + 0.036 * long), at(-0.004, y, 0.056 + 0.044 * long), at(-0.020, y, 0.050 + 0.030 * long), at(-0.014, y, 0.050)]
        rings = []
        for i, p in enumerate(line):
            d = unit(line[min(i + 1, 4)] - line[max(i - 1, 0)])
            side = np.cross(d, Y)
            rings.append((p, side * r * (1 - 0.07 * i), np.cross(d, side) * r * (1 - 0.07 * i), i / 4, skin))
        m.loft(rings, "hand", 5, caps=(True, True))
    # The thumb lies across the fingers' tips.
    a, b, e = at(-0.012, 0.030, 0.018), at(-0.028, 0.046, 0.044), at(-0.026, 0.030, 0.072)
    m.tube(a, b, 0.0145, 0.0120, "hand", 6, skin)
    m.tube(b, e, 0.0120, 0.0085, "hand", 6, skin)


def head(m, c, region):
    """A head with a face: an egg pushed in and out where its features are."""
    z_at, rx, ry, ahead = [np.array(v) for v in zip((-0.098, 0.030, 0.034, 0.028), (-0.085, 0.048, 0.058, 0.022), (-0.05, 0.064, 0.078, 0.007), (0.0, 0.073, 0.087, 0.0), (0.05, 0.075, 0.090, 0.0), (0.09, 0.055, 0.070, 0.0), (0.112, 0.012, 0.018, 0.0))]
    heights = m.pick((-0.098, -0.088, -0.076, -0.063, -0.052, -0.046, -0.041, -0.036, -0.029, -0.022, -0.008, 0.004, 0.012, 0.021, 0.032, 0.050, 0.080, 0.103, 0.112), (-0.098, -0.080, -0.050, -0.028, 0.012, 0.050, 0.112))
    front = m.pick((0, 0.09, 0.18, 0.29, 0.42, 0.56, 0.75, 1.0, 1.35, 1.8, 2.4, math.pi), (0, 0.22, 0.6, 1.2, 2.0, math.pi))
    angles = [-t for t in front[:0:-1]] + list(front)
    bell = lambda v, at, wide: math.exp(-(((v - at) / wide) ** 2))
    rows = []
    for z in heights:
        row = []
        for t in angles:
            a = abs(t)
            nose = np.interp(z, [-0.037, -0.031, -0.020, 0.018, 0.036], [0, 1, 0.92, 0.30, 0])
            push = 0.0290 * nose * bell(t, 0, 0.115 + 0.05 * bell(z, -0.028, 0.01))
            push += 0.0055 * bell(a, 0.34, 0.34) * bell(z, 0.034, 0.010) - 0.0085 * bell(a, 0.40, 0.20) * bell(z, 0.011, 0.013)
            push += 0.0050 * bell(a, 0.80, 0.28) * bell(z, -0.014, 0.018) - 0.0050 * bell(a, 0.85, 0.35) * bell(z, -0.052, 0.018)
            push += 0.0050 * bell(t, 0, 0.26) * (bell(z, -0.036, 0.0045) + bell(z, -0.049, 0.005)) - 0.0030 * bell(t, 0, 0.30) * bell(z, -0.0420, 0.0025)
            push += 0.0080 * bell(t, 0, 0.32) * bell(z, -0.080, 0.013)
            x, y = np.interp(z, z_at, rx) + push, np.interp(z, z_at, ry) + push
            p = c + vec(x * math.sin(t), np.interp(z, z_at, ahead) + y * math.cos(t), z)
            row.append(m.vertex(p, m.uv(region, 1 - float(face_u(-t)), 0.12 + 0.88 * (z + 0.098) / 0.21), on("head")))
        rows.append(row)
    for a, b in zip(rows, rows[1:]):
        for i in range(len(a) - 1):
            m.faces.append((a[i + 1], a[i], b[i], b[i + 1]))
    m.faces.append(tuple(rows[0][:-1]))
    if m.detail == 0:
        for s in (1, -1):
            # Ears: a shell with a lobe.
            e = c + vec(s * 0.0745, -0.006, -0.004)
            m.loft([(e + vec(s * k * 0.004, -0.002 * k, z), Y * 0.012 * w, -X * 0.005 * w, 0.5) for k, z, w in ((0, -0.024, 0.35), (0.5, -0.016, 0.7), (1, 0.004, 0.95), (1, 0.016, 0.9), (0, 0.026, 0.4))], "hand", 6, on("head"), caps=(True, True))


def beard(m, c):
    """A thin moustache and a tuft on the chin."""
    if m.detail > 1:
        return
    m.part, skin = BEARD, on("head")
    for s in (1, -1):
        m.tube(c + vec(s * 0.004, 0.094, -0.0365), c + vec(s * 0.031, 0.080, -0.047), 0.0045, 0.0020, "horse_hair", 4, skin, flat=0.6)
    m.tube(c + vec(0, 0.086, -0.078), c + vec(0, 0.088, -0.116), 0.0130, 0.0020, "horse_hair", m.pick(6, 4), skin, flat=0.7)
    m.part = 0


def skull(m, face):
    """Neck, face and ears; returns the middle of the head."""
    n = m.pick(14, 8, 5, 4)
    c = REST["head"] + vec(0, 0.012, 0.085)
    skin = on("head")
    if m.detail < 3:
        m.loft([ring(vec(0, -0.005, 1.37), 0.062, 0.062, 0.0, on("chest")), ring(vec(0, 0.0, 1.46), 0.050, 0.055, 0.1, skin)], "face", max(n - 4, 4), turn=-math.pi / 2)
    profile = [(-0.098, 0.030, 0.034, 0.028), (-0.085, 0.050, 0.060, 0.022), (-0.05, 0.066, 0.080, 0.006), (0.0, 0.074, 0.088, 0.0), (0.05, 0.075, 0.090, 0.0), (0.09, 0.055, 0.070, 0.0), (0.112, 0.020, 0.030, 0.0)]
    keep = m.pick((), (), (0, 3, 6), (0, 5))
    if m.detail < 2:
        head(m, c, face)
    else:
        m.loft([ring(c + vec(0, y, z), rx, ry, 0.12 + 0.88 * (z + 0.098) / 0.21, skin) for z, rx, ry, y in (profile[i] for i in keep)], face, n, caps=(True, True), turn=-math.pi / 2)
    return c


def hood(m, c, region, rows, start, flare, drop, reach):
    """A guard that hangs around the back of the neck, `reach` degrees wide."""
    cols = m.pick(9, 6)
    grid = []
    for r in range(rows):
        row = []
        for k in range(cols):
            a = math.radians(reach * (k / (cols - 1) - 0.5)) - math.pi / 2
            out = start + flare * r
            row.append(c + vec(math.cos(a) * out, math.sin(a) * out * 1.12, 0.045 - drop * r))
        grid.append(row)
    m.sheet(grid, region, on("head"))


def jingasa(m):
    n = m.pick(14, 8, 5, 4)
    c = skull(m, "face")
    skin = on("head")
    if m.detail < 3:
        headband(m, c, skin)
        cap(m, c, skin)
        beard(m, c)
    m.part = HAT if m.detail < 3 else 0
    if m.detail == 0:
        for s in (1, -1):
            # Cords that hold the hat.
            m.tube(c + vec(s * 0.074, 0.03, 0.055), c + vec(s * 0.030, 0.055, -0.098), 0.005, 0.005, "cord", 4, skin, caps=(False, False))
        # A cloth under the hat that keeps sun and rain off the neck.
        hood(m, c, "hemp", 3, 0.092, 0.030, 0.085, 150)
    # Jingasa: a low cone, curved a little, thin at the rim.
    n = m.pick(20, 10, 6, 5)
    b = c + vec(0, -0.004, 0.050)
    outer = [(0.205, 0.0, 0.0), (0.200, 0.006, 0.05), (0.130, 0.062, 0.4), (0.060, 0.108, 0.72), (0.012, 0.130, 1.0)]
    keep = m.pick(range(5), (0, 2, 4), (0, 4), (0, 4))
    m.loft([ring(b + Z * z, r, r, v, skin) for r, z, v in (outer[i] for i in keep)], "hat", n, caps=(False, True), turn=-math.pi / 2)
    if m.detail < 3:
        m.loft([ring(b + Z * 0.085, 0.05, 0.05, 0.02, skin), ring(b, 0.205, 0.205, 0.0, skin)], "hat", n)
    else:
        m.loft([ring(b + Z * 0.02, 0.01, 0.01, 0.02, skin), ring(b, 0.205, 0.205, 0.0, skin)], "hat", n)
    m.part = 0


def cap(m, c, skin):
    """An iron skullcap with a cloth behind, for those who could get one."""
    m.part = CAP
    b = c + vec(0, -0.004, 0.034)
    bowl = [(0.0, 0.098, 0.116), (0.045, 0.094, 0.110), (0.082, 0.066, 0.078), (0.103, 0.010, 0.012)]
    m.loft([ring(b + Z * z, x, y, k / 3, skin) for k, (z, x, y) in enumerate(bowl) if k in m.pick(range(4), (0, 1, 2, 3), (0, 1, 3))], "iron", m.pick(14, 8, 5), caps=(False, True), turn=-math.pi / 2)
    if m.detail < 2:
        m.loft([ring(b - Z * 0.004, 0.103, 0.121, 0.0, skin), ring(b + Z * 0.014, 0.101, 0.118, 1.0, skin)], "cord", m.pick(14, 8), turn=-math.pi / 2)
        hood(m, c, "hemp", m.pick(3, 2), 0.094, m.pick(0.018, 0.036), m.pick(0.075, 0.15), 190)
    m.part = 0


def cape(m):
    """Mino: a cape of rice straw against rain and snow."""
    m.part = CAPE
    cols, rows = m.pick(13, 8, 5, 4), m.pick(4, 3, 2, 2)
    for top, low, wide in ((1.425, 1.10, 0.0), (1.20, 0.80, 0.055))[: m.pick(2, 2, 1, 1)]:
        grid = []
        for r in range(rows):
            f = r / (rows - 1)
            shoulders = min(0.35 + f * 1.6, 1) if wide == 0 else 1
            grid.append([vec(math.cos(a) * (0.27 * shoulders + 0.05 * f + wide), math.sin(a) * (0.185 * (0.55 + 0.45 * shoulders) + 0.05 * f + wide), top + (low - top) * f - (0.025 * (k % 2) if r == rows - 1 else 0)) for k, a in enumerate(np.radians(np.linspace(-90 - 140, -90 + 140, cols)))])
        m.sheet(grid, "straw", on("chest", "spine", 0.3))
    m.part = 0


def horo(m):
    """A cloak on a frame of bamboo that swells behind a bodyguard as he rides:
    nobody on the field could miss him."""
    n = m.pick(18, 12, 7, 5)
    shape = [(0.98, -0.17, 0.05, 0.03), (1.06, -0.30, 0.22, 0.14), (1.26, -0.42, 0.33, 0.25), (1.52, -0.44, 0.36, 0.28), (1.76, -0.38, 0.30, 0.24), (1.92, -0.27, 0.16, 0.14), (1.97, -0.20, 0.03, 0.03)]
    keep = m.pick(range(7), (0, 1, 2, 3, 4, 5, 6), (0, 2, 4, 6), (0, 3, 6))
    m.loft([ring(vec(0, y, z), x, d, 0.02 + 0.96 * k / 6, on("chest")) for k, (z, y, x, d) in enumerate(shape) if k in keep], "sleeve", n, caps=(True, True), turn=math.pi / 2)
    if m.detail < 2:
        for s in (1, -1):
            m.tube(vec(s * 0.10, -0.16, 1.93), vec(s * 0.10, 0.02, 1.385), 0.008, 0.008, "cord", 4, on("chest"), caps=(False, False))


def headband(m, c, skin):
    """Hachimaki: a band in the clan's colour, tied behind, and the hair in a topknot."""
    m.part = HEADBAND
    n = m.pick(14, 8, 5)
    m.loft([ring(c + Z * 0.038, 0.080, 0.096, 0.0, skin), ring(c + Z * 0.068, 0.076, 0.091, 1.0, skin)], "cord", n, turn=-math.pi / 2)
    if m.detail < 2:
        knot = c + vec(0, -0.052, 0.104)
        m.tube(knot, knot + vec(0, -0.018, 0.038), 0.022, 0.017, "horse_hair", m.pick(7, 5), skin)
        m.tube(knot + vec(0, -0.018, 0.038), knot + vec(0, 0.050, 0.050), 0.016, 0.011, "horse_hair", m.pick(6, 4), skin)
        for s in (1, -1)[: m.pick(2, 1)]:
            m.box(c + vec(s * 0.018, -0.110, 0.010), X * 0.012, Y * 0.003, unit(vec(s * -0.25, 0.25, 1)) * 0.050, "cord", skin)
    m.part = 0


def kabuto(m, horns):
    """Helmet: `horns` is the size of the crest on its brow."""
    skin = on("head")
    c = skull(m, "menpo")
    n = m.pick(18, 10, 6, 5)
    b = c + vec(0, -0.008, 0.035)
    bowl = [(0.0, 0.112, 0.132), (0.05, 0.110, 0.128), (0.10, 0.082, 0.096), (0.128, 0.040, 0.046), (0.136, 0.008, 0.010)]
    m.loft([ring(b + Z * z, x, y, k / 4, skin) for k, (z, x, y) in enumerate(bowl) if k in m.pick(range(5), (0, 1, 2, 4), (0, 2, 4), (0, 2, 4))], "kabuto", n, caps=(False, True), turn=-math.pi / 2)
    # Neck guard of laced lames, turned back beside the face.
    if m.detail < 2:
        for r in range(m.pick(4, 2)):
            step = m.pick(1, 2)
            hood(m, c + vec(0, -0.006, 0.0 - 0.040 * r * step), "odoshi", 2, 0.118 + 0.021 * r * step, 0.024 * step, 0.046 * step, 232 - 6 * r)
    else:
        m.loft([ring(c + vec(0, -0.03, -0.13), 0.20, 0.20, 0.0, skin), ring(c + vec(0, -0.01, 0.04), 0.115, 0.13, 1.0, skin)], "odoshi", n)
    if m.detail < 2:
        # Peak over the eyes, and the wings of the first lame.
        m.box(b + vec(0, 0.128, 0.004), -X * 0.058, vec(0, 0.030, -0.014), vec(0, 0.002, 0.005), "kabuto", skin, uv=(0.4, 0.3, 0.6, 0.6))
        for s in (1, -1):
            m.box(c + vec(s * 0.128, 0.065, 0.028), vec(s * 0.026, 0.020, 0), vec(s * -0.003, 0.004, 0), Z * 0.028, "gold" if horns > 1 else "leather", skin)
    # Kuwagata: two flat horns that curve up and outwards. The general always
    # wears his; other samurai may have another crest.
    root = b + vec(0, 0.142, 0.030)
    choice = horns <= 1 and m.detail < 2
    if choice:
        other_crests(m, root, skin)
    m.part = HORNS if choice else 0
    if horns > 1:
        # A mane of white yak hair, as great lords wore, falls over the neck guard.
        for r in range(m.pick(3, 2, 1, 1)):
            step = m.pick(0.050, 0.075, 0.10, 0.10)
            rows = m.pick(3, 2, 2, 2)
            grid = []
            for q in range(rows):
                f = q / (rows - 1)
                grid.append([b + vec(math.cos(a) * (0.122 + 0.018 * r + 0.075 * f), math.sin(a) * (0.140 + 0.018 * r + 0.085 * f), 0.075 - step * r - 0.15 * f - (0.022 * (k % 2) if q == rows - 1 else 0)) for k, a in enumerate(np.radians(np.linspace(-90 - 128, -90 + 128, m.pick(17, 9, 6, 4))))])
            m.sheet(grid, "feather", skin)
    steps = m.pick(5, 3, 1, 1)
    for s in (1, -1):
        rings = []
        for k in range(steps + 1):
            f = k / steps
            p = root + vec(s * (0.016 + 0.105 * math.sin(f * 1.9) * horns), -0.012 * f, 0.215 * f * horns)
            w = 0.016 * horns * (1 - 0.55 * f) * m.pick(1, 1.1, 1.7, 2.2)
            rings.append((p, X * w, -Y * 0.003 * m.pick(1, 1, 2, 3), f, skin))
        m.loft(rings, "gold", 4, caps=(False, True))
    m.part = 0
    if horns > 1:
        m.tube(root + vec(0, -0.004, 0.035), root + vec(0, 0.006, 0.035), 0.040, 0.040, "gold", m.pick(12, 8, 5, 4), skin)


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


def haidate(m):
    """Aprons of splints over the thighs."""
    if m.detail >= 2:
        return
    for s, side in ((1, "r"), (-1, "l")):
        grid = []
        for r in range(m.pick(4, 2)):
            f = r / (m.pick(4, 2) - 1)
            z = 0.84 - 0.30 * f
            grid.append([vec(s * 0.095 + 0.125 * math.sin(a), 0.128 * math.cos(a) - 0.005 + 0.012 * f, z) for a in np.linspace(-1.25, 1.25, m.pick(6, 4))])
        m.sheet(grid, "splints", on("thigh_" + side), thickness=0.012)


def surcoat(m):
    """Jinbaori: the general's sleeveless coat, open in front."""
    cols, rows = m.pick(11, 7, 5, 4), m.pick(6, 4, 2, 2)
    grid = []
    for r in range(rows):
        f = r / (rows - 1)
        row = []
        for k in range(cols):
            a = math.radians(-90 - 128 + 256 * k / (cols - 1))
            wide = 0.205 + 0.10 * f + 0.012 * math.sin(k * 2.3) * f
            row.append(vec(math.cos(a) * wide * (0.80 + 0.2 * min(f * 4, 1)), math.sin(a) * (0.165 + 0.11 * f), 1.40 - 0.42 * f))
        grid.append(row)
    m.sheet(grid, "coat", on("chest", "spine", 0.3))


def flag(m, cloth="flag"):
    """Sashimono on a pole in a socket on the back."""
    s = on("flag")
    base = REST["flag"]
    top = 2.42
    pole = vec(0, base[1], 0)
    m.tube(pole + Z * 0.98, pole + Z * top, 0.011, 0.008, "wood", m.pick(6, 4, 3, 3), s, caps=(False, m.detail == 0))
    if m.detail == 0:
        m.box(pole + vec(0, 0.02, 1.12), X * 0.022, Y * 0.022, Z * 0.05, "iron", on("chest"))
        m.box(pole + vec(0, 0.02, 1.33), X * 0.022, Y * 0.022, Z * 0.018, "iron", on("chest"))
        m.tube(pole + vec(-0.17, 0, top - 0.02), pole + vec(0.17, 0, top - 0.02), 0.006, 0.006, "wood", 5, s)
    cols, rows = m.pick(7, 4, 2, 2), m.pick(8, 4, 2, 2)
    w, h = 0.165, 0.62
    grid = [
        [
            pole + vec(-w + 2 * w * c / (cols - 1), -0.012 - 0.028 * math.sin(c / (cols - 1) * 5.0 + r * 0.7) * (r / (rows - 1)) * (cols > 2), top - 0.025 - h * r / (rows - 1))
            for c in range(cols)
        ]
        for r in range(rows)
    ]
    # Seen from behind, the crest must not be mirrored either; it is symmetric.
    m.sheet(grid, cloth, s)


def sword(m, bone, hilt, d, length, sheath, bold=1.0):
    """A curved sword from its guard along d, with the hilt the other way."""
    d, up = unit(d), unit(vec(0, 0.25, 1))
    up = unit(up - d * np.dot(up, d))
    side = np.cross(d, up)
    steps = m.pick(6, 3, 1, 1)
    w, t = (0.017, 0.011) if sheath else (0.015, 0.004)
    w, t = w * bold, t * bold
    rings = []
    for k in range(steps + 1):
        f = k / steps
        c = hilt + d * length * f + up * (0.045 * length * 4 * f * (f - 1))
        r = 1.0 if f < 1 else 0.55
        rings.append((c, side * t * r, -up * w * r, 1 - f, on(bone)))
    m.loft(rings[::-1], "scabbard" if sheath else "steel", m.pick(6, 4, 3), caps=(True, True))
    m.tube(hilt, hilt - d * 0.22, 0.014, 0.013, "hilt", m.pick(6, 4, 3), on(bone), flat=0.75)
    if m.detail == 0:
        m.tube(hilt - d * 0.004, hilt + d * 0.004, 0.036, 0.036, "iron", 10, on(bone))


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
    n = m.pick(6, 4, 3, 3)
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
                a = m.vertex(end + X * 0.003, m.uv("string", 0, 0), w)
                b = m.vertex(end - X * 0.003, m.uv("string", 1, 0), w)
                c = m.vertex(nock - X * 0.003, m.uv("string", 1, 1), on("nock"))
                d = m.vertex(nock + X * 0.003, m.uv("string", 0, 1), on("nock"))
                m.faces += [(a, b, c, d), (d, c, b, a)]
    else:
        # Origin at the trigger; the barrel points along +z, sights towards +y.
        m.tube(vec(0, 0.012, 0.06), vec(0, 0.012, 1.02), 0.015, 0.013, "iron", m.pick(8, 5, 3, 3), w)
        m.tube(vec(0, -0.010, -0.02), vec(0, -0.006, 0.90), 0.019, 0.013, "wood", n, w)
        stock = [(vec(0, -0.010, 0.02), 0.020, 0.024), (vec(0, -0.040, -0.12), 0.017, 0.026), (vec(0, -0.075, -0.24), 0.018, 0.030)]
        m.loft([(c, X * a, unit(vec(0, 1, -0.25)) * b, k / 2, w) for k, (c, a, b) in enumerate(stock)][::-1], "wood", n, caps=(True, False))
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


def build(name, detail):
    moves, rank = MODELS[name]
    kind = moves.removeprefix("cav_")
    m = Shape(detail)
    legs(m)
    if rank == "ashigaru":
        skirt(m)
        torso(m)
        arms(m)
        jingasa(m)
        cape(m)
        flag(m)
        weapon(m, kind)
    else:
        haidate(m)
        skirt(m, "odoshi", 0.04)
        torso(m, "laced", "odoshi")
        arms(m, "odoshi", 1.75)
        kabuto(m, 1.45 if rank == "general" else 0.8)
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
        horse(m)
    return m
