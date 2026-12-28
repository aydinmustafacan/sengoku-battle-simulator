"""Flesh, sculpted: a man's head, hand and foot, and the iron mask that samurai
wear. Heads face +y around their middle; hands and feet are the right ones."""
import functools

import numpy as np

from sculpt import Clay, Sculpt, ball, cone
from shapes import unit, vec

EYE, LID = vec(0.0315, 0.0680, 0.0100), 0.0128


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def hairline(p):
    """How much hair grows at points: the pate is shaved, as was the custom."""
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    sides = smooth(0.030, 0.012, y - 0.10 * (z - 0.04)) * smooth(-0.048, -0.034, z + 0.55 * np.maximum(y + 0.02, 0) + 0.10 * np.minimum(y, 0))
    pate = smooth(0.052, 0.040, x) * smooth(-0.055, -0.035, y) * smooth(0.05, 0.07, z)
    ear = smooth(1.05, 0.9, np.hypot((y + 0.004) / 0.018, (z + 0.002) / 0.032)) * (x > 0.06)
    return sides * (1 - pate) * (1 - ear)


def head_clay():
    c = Clay()
    c.add(ball((0, -0.014, 0.036), (0.0715, 0.0905, 0.0760)))
    c.add(ball((0, 0.018, 0.034), (0.0610, 0.0650, 0.0600)), 0.03)
    # Face: cheeks, jaw, chin.
    c.add(ball((0, 0.026, -0.022), (0.0570, 0.0590, 0.0700)), 0.035)
    c.add(ball((0.0455, 0.0490, -0.0115), (0.0198, 0.0200, 0.0135)), 0.018)
    # Hollow below the cheekbone.
    c.cut(ball((0.0660, 0.0520, -0.0420), (0.0170, 0.0200, 0.0170)), 0.022)
    c.add(cone((0.0530, -0.0020, -0.0360), (0.0490, 0.0080, -0.0560), 0.0130, 0.0120), 0.022)
    c.add(cone((0.0490, 0.0080, -0.0560), (0.0140, 0.0700, -0.0840), 0.0120, 0.0115), 0.020)
    c.add(ball((0, 0.0760, -0.0850), (0.0170, 0.0130, 0.0125)), 0.016)
    c.add(ball((0, 0.0660, -0.0550), (0.0290, 0.0215, 0.0220)), 0.022)
    # Neck, with the muscle that runs from behind the ear to the collarbone.
    c.add(cone((0, -0.024, -0.030), (0, -0.018, -0.160), (0.0500, 0.0540), (0.0560, 0.0580)), 0.030)
    c.add(cone((0.0480, -0.022, -0.030), (0.0160, 0.030, -0.150), 0.0110, 0.0100), 0.020)
    c.add(ball((0, 0.034, -0.120), (0.0100, 0.0095, 0.0130)), 0.014)
    # Brow, sockets.
    c.add(cone((0.0100, 0.0800, 0.0270), (0.0430, 0.0690, 0.0300), 0.0080, 0.0070), 0.016)
    c.cut(ball((0.0310, 0.0920, 0.0120), (0.0165, 0.0150, 0.0100)), 0.016)
    # Nose.
    c.add(cone((0, 0.0790, 0.0200), (0, 0.0975, -0.0170), (0.0060, 0.0080), (0.0085, 0.0090)), 0.013)
    c.add(ball((0, 0.0990, -0.0235), (0.0098, 0.0092, 0.0084)), 0.007)
    c.add(ball((0.0125, 0.0895, -0.0265), (0.0064, 0.0088, 0.0066)), 0.007)
    c.cut(ball((0.0063, 0.0935, -0.0345), (0.0034, 0.0055, 0.0042)), 0.003)
    # The fold from the nose to the corner of the mouth.
    c.cut(cone((0.0200, 0.0870, -0.0260), (0.0305, 0.0720, -0.0500), 0.0028, 0.0026), 0.011)
    # Lips.
    c.add(cone((0, 0.0895, -0.0460), (0.0200, 0.0770, -0.0495), (0.0050, 0.0050), (0.0025, 0.0030)), 0.006)
    c.add(cone((0, 0.0880, -0.0570), (0.0175, 0.0770, -0.0540), (0.0058, 0.0055), (0.0030, 0.0032)), 0.006)
    c.cut(cone((0, 0.0960, -0.0512), (0.0240, 0.0800, -0.0520), 0.0014, 0.0012), 0.0030)
    c.cut(cone((0, 0.0945, -0.0400), (0, 0.0930, -0.0330), 0.0016, 0.0014), 0.006)
    c.cut(ball((0, 0.0890, -0.0685), (0.0180, 0.0060, 0.0045)), 0.010)
    # Eyes: the ball between two lids, narrow and a little raised outwards.
    c.add(ball(EYE, LID + 0.0022), 0.005)
    slit = unit(vec(1, -0.30, 0.10))
    c.cut(ball(EYE + vec(0.0004, 0.0160, -0.0010), (0.0128, 0.0130, 0.0034), x=slit, y=(0.3, 1, 0)), 0.0016)
    c.add(ball(EYE, LID), 0.0002)
    # Ear: a shell with a rim.
    lobe = vec(0.0725, -0.0060, -0.0010)
    c.add(ball(lobe, (0.0070, 0.0165, 0.0290), x=(1, 0.35, 0), y=(-0.35, 1, 0.25)), 0.006)
    c.cut(ball(lobe + vec(0.0070, 0.0030, 0.0030), (0.0052, 0.0090, 0.0165), x=(1, 0.35, 0), y=(-0.35, 1, 0.25)), 0.005)
    c.add(ball(lobe + vec(0.0025, 0.0075, -0.0020), (0.0034, 0.0045, 0.0062)), 0.004)
    # Hair lies a few millimetres thick.
    c.warp(lambda p: -0.0045 * hairline(p))
    return c


@functools.cache
def head():
    return Sculpt(head_clay(), (0, -0.115, -0.150), (0.090, 0.120, 0.118), 0.0018, (4200, 1000, 260, 150, 40))


def paint_head(p, noise):
    x, y, z = p.T
    n = len(p)
    bell = lambda cx, cy, cz, r: np.exp(-(((x - cx) ** 2 + (y - cy) ** 2 + (z - cz) ** 2) / r**2))
    coarse, mid, pore = noise(p * 28, 11), noise(p * 90, 12), noise(p * 620, 13)
    color = np.array([0.700, 0.505, 0.385]) * (0.90 + 0.12 * coarse + 0.09 * mid)[:, None]
    rough = 0.50 + 0.10 * mid + 0.10 * pore
    height = 0.55 * pore + 0.45 * mid

    def lay(where, c, r=None):
        nonlocal color, rough
        w = np.clip(where, 0, 1)
        color = color * (1 - w[:, None]) + np.array(c) * w[:, None]
        if r is not None:
            rough = rough * (1 - w) + r * w

    # Blood under thin skin: nose, cheeks, ears. Sun on the brow.
    red = 0.42 * bell(0, 0.100, -0.024, 0.016) + 0.30 * bell(0.045, 0.060, -0.018, 0.024) + 0.55 * bell(0.078, -0.004, 0.0, 0.026)
    lay(red, (0.690, 0.375, 0.290))
    # Weathered in blotches, and drawn: shade in the sockets, under the eyes and
    # the cheekbones, beside the nose.
    lay(0.34 * smooth(0.50, 0.80, 0.6 * coarse + 0.4 * noise(p * 55, 17)) * (y > -0.02), (0.560, 0.345, 0.240))
    socket = np.exp(-(((x - 0.031) / 0.017) ** 2) - ((z - 0.013) / 0.0105) ** 2) * smooth(0.045, 0.060, y)
    bag = np.exp(-(((x - 0.030) / 0.013) ** 2) - ((z + 0.0035 + 0.10 * (x - 0.03)) / 0.0035) ** 2) * smooth(0.05, 0.065, y)
    hollow = np.exp(-(((x - 0.053) / 0.014) ** 2) - ((z + 0.042) / 0.016) ** 2) * (y > 0.01)
    fold = np.exp(-(((x - 0.0205 - 0.42 * (-0.026 - z)) / 0.0030) ** 2)) * smooth(-0.056, -0.046, z) * smooth(-0.020, -0.028, z) * (y > 0.05)
    color *= (1 - 0.34 * socket - 0.16 * bag - 0.24 * hollow - 0.30 * fold)[:, None]
    lay(0.25 * bag, (0.480, 0.290, 0.250))
    rough = rough - 0.10 * bell(0, 0.098, -0.020, 0.02) - 0.08 * bell(0, 0.075, 0.06, 0.03)
    # Creases: brow, corners of the eyes, beside the mouth.
    lines = 0.5 * np.exp(-(((z - 0.056 - 0.004 * np.sin(x * 60)) / 0.0013) ** 2)) * (x < 0.036) + 0.4 * np.exp(-(((z - 0.066 - 0.004 * np.sin(x * 50)) / 0.0013) ** 2)) * (x < 0.032)
    crow = sum(np.exp(-(((z - 0.010 - k * (x - 0.046)) / 0.0010) ** 2)) for k in (-0.55, 0.0, 0.5)) * smooth(0.045, 0.049, x) * smooth(0.062, 0.054, x) * (y > 0.02)
    lines = np.where(y > 0.02, lines, 0) + 0.6 * crow
    height -= 3.0 * lines
    color *= (1 - 0.30 * lines)[:, None]
    # Lips.
    lip = np.maximum(np.exp(-(((z + 0.0462) / 0.0036) ** 4)), np.exp(-(((z + 0.0572) / 0.0044) ** 4))) * smooth(0.0235, 0.017, x) * (y > 0.068)
    lay(0.62 * lip, (0.560, 0.300, 0.250), 0.42)
    lay(0.85 * np.exp(-(((z + 0.0513) / 0.0011) ** 2)) * smooth(0.026, 0.021, x) * (y > 0.068), (0.14, 0.06, 0.05), 0.6)
    lay(np.linalg.norm((p - vec(0.0063, 0.0935, -0.0335)) / vec(0.0046, 0.009, 0.0042), axis=1) < 1, (0.13, 0.06, 0.05), 0.7)
    # Stubble: a shadow with single hairs in it.
    beard = smooth(0.060, 0.045, x) * smooth(-0.022, -0.042, z + 0.25 * np.maximum(x - 0.02, 0)) * smooth(-0.105, -0.085, z) * (y > 0.005) * (1 - lip)
    beard = np.maximum(beard, 0.9 * np.exp(-(((z + 0.0375) / 0.0050) ** 2)) * smooth(0.030, 0.018, x) * (y > 0.07))
    lay(beard * (0.30 + 0.22 * smooth(0.35, 0.75, noise(p * (900, 900, 420), 14))), (0.20, 0.160, 0.145), 0.7)
    # Brows: hairs that lean outwards.
    arch = 0.0300 + 0.0040 * np.sin(np.clip((x - 0.010) / 0.038, 0, 1) * 2.4)
    brow = np.exp(-(((z - arch) / 0.0036) ** 4)) * smooth(0.009, 0.014, x) * smooth(0.051, 0.043, x) * (y > 0.03)
    lay(brow * (0.55 + 0.6 * smooth(0.35, 0.6, noise(np.stack([x * 260 + z * 500, y * 260, z * 900 - x * 420], -1), 15))), (0.060, 0.045, 0.038), 0.6)
    # Lashes and the wet eye.
    away = np.linalg.norm(p - EYE, axis=1)
    ball_ = away < LID + 0.0007
    front = y > EYE[1] + 0.004
    lay(np.exp(-(((away - LID - 0.0015) / 0.0008) ** 2)) * front * 0.75 * (z > EYE[2] - 0.004), (0.050, 0.030, 0.026), 0.5)
    eye = ball_ & front
    gaze = np.hypot(x - EYE[0] + 0.0006, z - EYE[2] - 0.0002)
    # The lid's shade falls on the upper half.
    white = np.array([0.52, 0.455, 0.40]) * ((1 - 0.40 * smooth(0.006, 0.011, gaze)) * (1 - 0.45 * smooth(-0.0005, 0.0030, z - EYE[2])))[:, None]
    iris = np.array([0.095, 0.050, 0.030])
    at = np.where((gaze < 0.0066)[:, None], iris, white)
    at = np.where((gaze < 0.0026)[:, None], 0.012, at)
    # A spark of the sky, which the game's light is too coarse to give.
    at = np.where((np.hypot(x - EYE[0] - 0.0014, z - EYE[2] - 0.0014) < 0.0007)[:, None], 0.60, at)
    color[eye], rough[eye], height[eye] = at[eye], 0.10, 0
    # Hair, combed back and oiled; blue-grey stubble on the shaved pate.
    pate = smooth(0.052, 0.040, x) * smooth(0.058, 0.074, z) * smooth(0.040, 0.020, y)
    lay(0.40 * pate, (0.30, 0.29, 0.29), 0.5)
    hair = hairline(p)
    strand = noise(np.stack([x * 420, y * 26, (z - 0.4 * y) * 420], -1), 16)
    lay(smooth(0.25, 0.6, hair + 0.35 * (strand - 0.5)), (0.050, 0.043, 0.041), 0.50)
    color *= (1 + 0.8 * (strand - 0.5) * (hair > 0.4))[:, None]
    height += 5.0 * strand * (hair > 0.35)
    return color, np.zeros(n), height, rough


def mask_clay():
    """Menpo: an iron half mask, scowling, with a throat guard hung below."""
    face = head_clay()
    c = Clay()
    c.add(lambda p: face(p) - 0.0055)
    # Bold cheeks and chin.
    c.add(ball((0.0430, 0.0600, -0.0260), (0.0190, 0.0170, 0.0120)), 0.012)
    c.add(ball((0, 0.0860, -0.0860), (0.0190, 0.0150, 0.0130)), 0.012)
    for k in range(3):
        c.cut(cone((0.0200, 0.0920, -0.0330 - 0.012 * k), (0.0560, 0.0440, -0.0380 - 0.014 * k), 0.0022, 0.0018), 0.006)
    c.cut(ball((0, 0.1130, -0.0530), (0.0230, 0.0160, 0.0062)), 0.003)
    c.add(ball((0, 0.1010, -0.0220), (0.0120, 0.0120, 0.0110)), 0.008)
    # Open above, behind, and to the skin.
    c.cut(ball((0, 0.10, 0.1160), (0.2, 0.2, 0.1250)), 0.004)
    c.cut(ball((0, -0.182, 0), (0.3, 0.2, 0.3)), 0.004)
    c.cut(ball((0, -0.02, -0.300), (0.3, 0.3, 0.1980)), 0.004)
    return c


@functools.cache
def mask():
    return Sculpt(mask_clay(), (0, -0.02, -0.120), (0.090, 0.135, 0.020), 0.0020, (1300, 420, 110, 70, 24))


def paint_mask(p, noise):
    x, y, z = p.T
    n = len(p)
    coarse, mid, fine = noise(p * 40, 21), noise(p * 140, 22), noise(p * 500, 23)
    color = np.array([0.175, 0.060, 0.045]) * (0.75 + 0.5 * coarse)[:, None]
    rough = 0.30 + 0.20 * mid
    # Worn to the iron on the high places.
    worn = smooth(0.55, 0.72, 0.6 * mid + 0.4 * coarse)[:, None] * 0.7
    color = color * (1 - worn) + 0.20 * worn
    mouth = np.linalg.norm((p - vec(0, 0.0940, -0.0530)) / vec(0.0245, 0.03, 0.0066), axis=1) < 1
    color[mouth] = 0.018
    teeth = mouth & (z > -0.0520) & (np.sin(x * 900) > -0.7)
    color[teeth] = (0.55, 0.46, 0.28)
    whisker = np.exp(-(((z + 0.0400 + 0.25 * x) / 0.0032) ** 2)) * smooth(0.034, 0.026, x) * smooth(0.002, 0.005, x) * (noise(np.stack([x * 300, y * 50, z * 900], -1), 24) > 0.38)
    color = color * (1 - whisker[:, None]) + np.array([0.52, 0.48, 0.42]) * whisker[:, None]
    return color, np.zeros(n), 0.6 * fine + 3 * whisker, rough


# --- hand and foot


GRIP = [  # across the palm, radius, length: forefinger to little finger
    (0.031, 0.0090, 0.96), (0.0110, 0.0095, 1.0), (-0.0085, 0.0090, 0.97), (-0.0270, 0.0078, 0.86),
]


def fist_clay():
    """Closed around a shaft along y. Hangs down from the wrist at the origin;
    x > 0 is the outer side, where the knuckles are."""
    c = Clay()
    at = lambda out, ahead, down: vec(out, ahead, -down)
    c.add(cone(at(-0.002, -0.001, -0.035), at(0.002, 0.0, 0.004), (0.0205, 0.0265), (0.0195, 0.0280)))
    c.add(cone(at(0.004, 0.001, 0.010), at(0.012, 0.003, 0.050), (0.0150, 0.0300), (0.0115, 0.0385)), 0.016)
    for y, r, long in GRIP:
        line = [at(0.0170, y * 0.95, 0.050), at(0.0215, y, 0.052 + 0.036 * long), at(-0.0040, y, 0.056 + 0.045 * long), at(-0.0205, y * 0.97, 0.050 + 0.026 * long)]
        for k, (a, b) in enumerate(zip(line, line[1:])):
            c.add(cone(a, b, r * (1.04 - 0.05 * k), r * (0.99 - 0.06 * k)), 0.0045)
        # Knuckle, and the tendon that leads to it.
        c.add(ball(at(0.0225, y * 0.97, 0.052), (0.0070, r * 0.95, 0.0095)), 0.006)
        c.add(cone(at(0.0185, y * 0.45, 0.010), at(0.0215, y * 0.93, 0.046), 0.0024, 0.0030), 0.007)
    a, b, e = at(-0.006, 0.026, 0.014), at(-0.0265, 0.042, 0.042), at(-0.0290, 0.024, 0.0720)
    c.add(cone(a, b, 0.0150, 0.0105), 0.012)
    c.add(cone(b, e, 0.0105, 0.0085), 0.005)
    c.add(ball(at(-0.0060, 0.010, 0.030), (0.0140, 0.0220, 0.0200)), 0.012)
    return c


@functools.cache
def fist():
    return Sculpt(fist_clay(), (-0.050, -0.055, -0.125), (0.045, 0.065, 0.032), 0.0016, (1500, 260, 70, 40, 14), half=False)


def paint_fist(p, noise):
    x, y, z = p.T
    coarse, mid, fine = noise(p * 60, 31), noise(p * 200, 32), noise(p * 800, 33)
    color = np.array([0.690, 0.490, 0.370]) * (0.88 + 0.14 * coarse + 0.10 * mid)[:, None]
    knuckle = np.zeros(len(p))
    for f, r, long in GRIP:
        knuckle += np.exp(-(((x - 0.025) / 0.012) ** 2 + ((y - f) / 0.008) ** 2 + ((z + 0.054) / 0.010) ** 2))
        knuckle += 0.8 * np.exp(-(((x - 0.022) / 0.012) ** 2 + ((y - f) / 0.008) ** 2 + ((z + 0.052 + 0.036 * long) / 0.008) ** 2))
    k = np.clip(knuckle, 0, 1)[:, None] * 0.40
    color = color * (1 - k) + np.array([0.660, 0.370, 0.290]) * k
    # Dirt in the creases between the fingers, and nails.
    gap = np.min([np.abs(y - g) for g in (0.021, 0.0013, -0.0178)], axis=0)
    color *= (1 - 0.35 * np.exp(-((gap / 0.0018) ** 2)) * (z < -0.055))[:, None]
    nail = (np.linalg.norm((p - vec(-0.0370, 0.0250, -0.0660)) / vec(0.006, 0.0062, 0.0075), axis=1) < 1)
    color[nail] = (0.70, 0.55, 0.45)
    height = 1.0 * fine + 1.2 * mid - 1.6 * k[:, 0] * np.sin(z * 2600)
    return np.clip(color, 0, 1), np.zeros(len(p)), height, np.where(nail, 0.30, 0.55 + 0.12 * mid)


def foot_clay():
    """The ankle at the origin's height 0.085, the sole at 0.012, toes ahead."""
    c = Clay()
    c.add(cone((0, -0.018, 0.150), (0, -0.018, 0.080), (0.0290, 0.0340), (0.0300, 0.0370)))
    c.add(ball((0, -0.045, 0.040), (0.0285, 0.0310, 0.0300)), 0.020)
    c.add(cone((0, -0.010, 0.066), (0.002, 0.095, 0.034), (0.0300, 0.0300), (0.0390, 0.0190)), 0.025)
    c.add(ball((0.002, 0.095, 0.030), (0.0440, 0.0400, 0.0175)), 0.016)
    for k, (x, y, r) in enumerate(((-0.028, 0.158, 0.0125), (-0.0065, 0.160, 0.0085), (0.0095, 0.153, 0.0080), (0.0240, 0.143, 0.0076), (0.0370, 0.130, 0.0072))):
        c.add(cone((x * 0.92, 0.112, 0.026), (x, y, 0.0205), r * 0.95, r), 0.007)
    for s in (1, -1):
        c.add(ball((s * 0.0300, -0.018, 0.092), (0.0085, 0.0110, 0.0120)), 0.010)
    c.cut(ball((0, 0, -0.988), (1, 1, 1.0)), 0.003)
    return c


@functools.cache
def foot():
    return Sculpt(foot_clay(), (-0.060, -0.090, 0.004), (0.060, 0.180, 0.106), 0.0024, (1100, 240, 60, 40, 14), half=False)


def paint_foot(p, noise):
    x, y, z = p.T
    coarse, mid, fine = noise(p * 45, 41), noise(p * 160, 42), noise(p * 600, 43)
    color = np.array([0.640, 0.450, 0.340]) * (0.82 + 0.20 * coarse + 0.12 * mid)[:, None]
    # Marched in all day.
    dust = np.clip(smooth(0.075, 0.015, z + 0.03 * (mid - 0.5)) * 0.75, 0, 1)[:, None]
    color = color * (1 - dust) + np.array([0.33, 0.26, 0.18]) * dust
    # Tabi were for samurai; this is the split between the toes.
    toes = np.min([np.abs(x - t) for t in (-0.0160, 0.0015, 0.0165, 0.0300)], axis=0)
    color *= (1 - 0.45 * np.exp(-((toes / 0.0018) ** 2)) * (y > 0.118))[:, None]
    return color, np.zeros(len(p)), 1.2 * fine + mid, 0.70 + 0.1 * mid
