"""What stands in the baileys of a castle: halls, barracks, storehouses and
stables, fire baskets, and what a garrison keeps at hand. Made like the parts in
castle.py, but the simulation knows nothing of them. They face +y, z = 0 is the
ground; game_render's bailey.rs knows how much room each needs."""
import math

import numpy as np

from buildings import X, Y, pole, walls
from castle import Plant
from castle_roof import SIDES, gable, hip_and_gable, straight, sweep, trim, wavy
from nature import SEEN, SEEN_AND_SHADOW, Z
from shapes import unit, vec


def plinth(m, w, d, high):
    m.block(vec(0, 0, high / 2 - 0.15), X * w, Y * d, Z * (high / 2 + 0.15), "stone", shade=(0.55, 0.8))


def long_roof(m, w, d, eave, ridge, face="white", over=0.55, pendant=None):
    """A gabled roof with its ridge along x over walls of half sizes w, d."""
    out = 0.95
    for s in (1, -1):
        gable(m, vec(s * (w + over), 0, eave), X * s, d + out, ridge - eave, w + over, straight(0.10), face, over, cap=0, pendant=pendant, rows=m.pick(3, 2, 1))
        a, b = vec(s * (w + over), s * (d + out), eave), vec(-s * (w + over), s * (d + out), eave)
        trim(m, a - Z * 0.22, b - Z * 0.22, b, a, "eave", Y * s, shade=(0.8, 0.95))
        if m.detail < 3:
            c, e = vec(-s * w, s * d, eave + 0.18), vec(s * w, s * d, eave + 0.18)
            trim(m, c, e, a - Z * 0.20, b - Z * 0.20, "rafters", -Z, shade=(0.45, 0.7), passes=SEEN)
    for s in (1, -1):
        sweep(m, [vec(0, 0, ridge), vec(s * (w + over + 0.05), 0, ridge + 0.05)], 0.16, 0.30)


def door(m, x, y, z, wide, high, region="planks"):
    """Two leaves in a frame, in a wall that looks along +y."""
    m.block(vec(x, y + 0.03, z + high / 2), X * wide, Y * 0.05, Z * high / 2, region, shade=(0.45, 0.6))
    if m.detail < 2:
        for s in (1, -1):
            m.block(vec(x + s * (wide + 0.07), y + 0.06, z + high / 2), X * 0.09, Y * 0.09, Z * (high / 2 + 0.05), "beam", shade=(0.5, 0.7))
        m.block(vec(x, y + 0.06, z + high + 0.08), X * (wide + 0.22), Y * 0.10, Z * 0.10, "beam", shade=(0.5, 0.7))
        m.block(vec(x, y + 0.09, z + high / 2), X * 0.03, Y * 0.03, Z * high / 2, "beam", shade=(0.3, 0.4))


def barracks(m):
    """A nagaya: one long row of rooms."""
    w, d = 6.9, 2.4
    plinth(m, w + 0.25, d + 0.25, 0.35)
    walls(m, w, d, 0.35, 3.35, "castle")
    long_roof(m, w, d, 3.25, 5.35)
    if m.detail < 3:
        for x in (-4.6, 0.0, 4.6):
            door(m, x, d, 0.35, 0.72, 1.95)
            m.block(vec(x, d + 0.6, 0.12), X * 0.8, Y * 0.30, Z * 0.12, "stone", shade=(0.6, 0.8))
    if m.detail < 2:
        # Spears under the eaves, along the back.
        for k in range(4):
            pole(m, vec(-3.2, -d - 0.16, 1.5 + 0.16 * k), vec(1.4, -d - 0.16, 1.5 + 0.16 * k), 0.022, "culm", 4)


def storehouse(m):
    """A kura: thick white walls on boards, a heavy door, one small window."""
    w, d = 2.9, 2.3
    plinth(m, w + 0.3, d + 0.3, 0.55)
    walls(m, w, d, 0.55, 1.75, "planks")
    walls(m, w + 0.04, d + 0.04, 1.75, 4.65, "white")
    long_roof(m, w, d, 4.55, 6.5, over=0.45)
    if m.detail < 3:
        door(m, 0, d + 0.04, 0.55, 0.85, 2.0)
        m.block(vec(0, d + 0.65, 0.2), X * 1.1, Y * 0.35, Z * 0.2, "stone", shade=(0.6, 0.8))
        a, b = vec(1.35, d + 1.05, 2.72), vec(-1.35, d + 1.05, 2.72)
        m.panel(a, b, b + vec(0, -1.05, 0.5), a + vec(0, -1.05, 0.5), "tiles")
        trim(m, a - Z * 0.18, b - Z * 0.18, b, a, "eave", Y)
        m.block(vec(0, d + 0.06, 3.75), X * 0.42, Y * 0.06, Z * 0.36, "dark", shade=(0.8, 1.0))


def stable(m):
    """Open to the front, with bars and straw."""
    w, d = 5.6, 2.3
    m.panel(vec(-w, -d, 0.03), vec(w, -d, 0.03), vec(w, d, 0.03), vec(-w, d, 0.03), "straw_rope", shade=(0.7, 0.7), passes=SEEN)
    q = lambda x, y, z: vec(x * w, y * d, z)
    for a, b, o in (((1, -1), (-1, -1), -Y), ((1, 1), (1, -1), X), ((-1, -1), (-1, 1), -X)):
        c, e = q(*a, 0), q(*b, 0)
        m.block((c + e) / 2 + Z * 1.3, (e - c) / 2, o * 0.06, Z * 1.3, "planks", shade=(0.5, 0.75))
    for k in range(5):
        x = -w + 2 * w * k / 4
        m.block(vec(x, d, 1.35), X * 0.11, Y * 0.11, Z * 1.35, "beam", shade=(0.6, 0.85))
        if m.detail < 3 and k < 4:
            if k:
                m.block(vec(x, 0, 0.75), X * 0.04, Y * d, Z * 0.7, "planks", shade=(0.35, 0.55))
            for z in (0.62, 1.12):
                m.block(vec(x + w / 4, d + 0.02, z), X * w / 4, Y * 0.05, Z * 0.05, "beam", shade=(0.6, 0.85))
            m.block(vec(x + w / 4, d + 0.55, 0.28), X * 0.62, Y * 0.24, Z * 0.26, "planks", shade=(0.5, 0.8))
    m.block(vec(0, d, 2.62), X * (w + 0.1), Y * 0.12, Z * 0.14, "beam", shade=(0.6, 0.8), bottom=True)
    long_roof(m, w, d, 2.65, 4.5, face="lattice")


def hall(m):
    """A goten, where the lord lives and holds council: a wide roof, a veranda."""
    w, d = 7.6, 4.6
    plinth(m, w + 0.3, d + 0.3, 0.5)
    m.block(vec(0, 0, 0.72), X * (w + 1.15), Y * (d + 1.15), Z * 0.07, "planks", shade=(0.5, 0.85), bottom=True)
    walls(m, w, d, 0.7, 3.95, "castle")
    hip_and_gable(m, (w + 1.9, d + 1.9), 3.7, (w - 1.9, d - 1.9), 5.2, 7.2, (w, d, 3.93), curl=0.35, over=0.5)
    if m.detail > 2:
        return
    for a, b in SIDES:
        p, q = vec(a[0] * (w + 1.0), a[1] * (d + 1.0), 0), vec(b[0] * (w + 1.0), b[1] * (d + 1.0), 0)
        n = round(np.linalg.norm(q - p) / m.pick(2.4, 2.4, 5.0))
        for k in range(n):
            m.block(p + (q - p) * k / n + Z * 1.95, X * 0.08, Y * 0.08, Z * 1.95, "beam", shade=(0.55, 0.75))
    door(m, 0, d, 0.78, 1.5, 2.2, "shoji")
    # A porch with a wavy gable, and steps up to it.
    for s in (1, -1):
        m.block(vec(s * 2.1, d + 3.1, 1.6), X * 0.13, Y * 0.13, Z * 1.6, "beam", shade=(0.55, 0.75))
    m.block(vec(0, d + 2.2, 0.42), X * 2.1, Y * 1.1, Z * 0.36, "planks", shade=(0.5, 0.85))
    m.block(vec(0, d + 3.6, 0.14), X * 1.5, Y * 0.35, Z * 0.20, "stone", shade=(0.6, 0.8))
    m.block(vec(0, d + 3.1, 3.12), X * 2.35, Y * 0.12, Z * 0.14, "beam", shade=(0.6, 0.8), bottom=True)
    gable(m, vec(0, d + 3.6, 3.25), Y, 2.75, 1.25, 3.4, wavy, rows=m.pick(10, 6, 4), over=0.4, board=0.32, cap=0.13)


def house(detail, seed):
    """Seeds: barracks, storehouse, stable, hall."""
    m = Plant(detail, seed)
    (barracks, storehouse, stable, hall)[seed - 1](m)
    return m


def brazier(detail, seed):
    """A kagaribi: an iron basket of burning pine on three poles. The game adds
    the flames, whose foot is `FLAMES` in bailey.rs."""
    m = Plant(detail, seed)
    n = m.pick(3, 3, 3, 3)
    for k in range(n):
        a = math.tau * k / n
        out = vec(math.cos(a), math.sin(a), 0)
        pole(m, out * 0.52, out * -0.10 + Z * 1.32, m.pick(0.03, 0.03, 0.04, 0.06), "dark", m.pick(5, 4, 3, 3))
    r = m.pick(10, 8, 5, 4)
    m.core([(Z * 0.98, 0.0, 0.0), (Z * 1.0, 0.14, 0.14), (Z * 1.18, 0.27, 0.27), (Z * 1.36, 0.32, 0.32)], "dark", r, SEEN_AND_SHADOW, 0, 1.6, leaf=0)
    if m.detail < 2:
        for k in range(m.pick(6, 4)):
            a = 2.4 * k
            c = vec(math.cos(a) * 0.08, math.sin(a) * 0.08, 1.36 + 0.03 * k)
            m.block(c, vec(math.cos(a), math.sin(a), 0.25) * 0.24, vec(-math.sin(a), math.cos(a), 0) * 0.045, Z * 0.045, "bark", shade=(0.3, 0.45), bottom=True)
    return m


def bale(m, c, along, r=0.25, long=0.42):
    m.limb([c - along * long, c - along * (long - 0.06), c + along * (long - 0.06), c + along * long], [r * 0.6, r, r, r * 0.6], "straw_rope", m.pick(9, 7, 5, 4), 0, (0, 0), (0.85, 0.85))
    if m.detail < 3:
        u = unit(np.cross(along, Z))
        for s in (1, -1):
            m.disc(c + along * long * s, u * r * 0.6, np.cross(along * s, u) * r * 0.6, "straw_rope", m.pick(9, 7, 5), shade=0.6)


def tub(m, c, r, high):
    n = m.pick(12, 9, 6, 5)
    m.core([(c, r * 0.88, r * 0.88), (c + Z * high, r, r), (c + Z * high, r * 0.86, r * 0.86), (c + Z * high * 0.86, 0, 0)], "planks", n, SEEN_AND_SHADOW, 0, 0.8, leaf=0)
    if m.detail < 2:
        for f in (0.22, 0.75):
            p = c + Z * high * f
            m.limb([p - Z * 0.03, p + Z * 0.03], [r * (0.89 + 0.12 * f) + 0.012] * 2, "culm", n, SEEN, (0, 0), (0.6, 0.6))


def stores(detail, seed):
    """Seeds: spears and shields in racks, bales of rice, tubs of water against fire."""
    m = Plant(detail, seed)
    if seed == 1:
        for x in (-1.7, 1.7):
            m.block(vec(x, 0, 0.75), X * 0.06, Y * 0.06, Z * 0.75, "beam", shade=(0.6, 0.85))
            m.block(vec(x, 0, 0.06), X * 0.07, Y * 0.45, Z * 0.06, "beam", shade=(0.6, 0.85))
        for z in (0.55, 1.35):
            m.block(vec(0, 0, z), X * 1.8, Y * 0.05, Z * 0.05, "beam", shade=(0.6, 0.85), bottom=True)
        n = m.pick(11, 9, 5, 3)
        for k in range(n):
            x = -1.5 + 3.0 * k / (n - 1)
            foot, top = vec(x, 0.34, 0), vec(x + 0.02 * (k % 3), -0.42, 3.0 + 0.12 * (k % 2))
            pole(m, foot, top, m.pick(0.02, 0.024, 0.035, 0.06), "vermilion" if k % 4 else "dark", m.pick(5, 4, 3, 3))
            if m.detail < 2:
                pole(m, top, top + unit(top - foot) * 0.30, 0.02, "white", 4)
        # Shields of planks, leaning together.
        for k in range(m.pick(4, 4, 2, 0)):
            c = vec(2.35 + 0.10 * k, 0.15, 0.68)
            m.block(c, vec(0.03, 0, 0.0) + X * 0.01, Y * 0.36, vec(0.16, 0, 0.68), "planks", shade=(0.5, 0.8))
        return m
    if seed == 2:
        m.block(vec(0, 0, 0.08), X * 1.65, Y * 0.72, Z * 0.06, "planks", shade=(0.5, 0.75))
        for row in range(m.pick(3, 3, 3, 1)):
            for k in range(5 - row):
                x = (k - (4 - row) / 2) * 0.62
                for y in (-0.36, 0.36) if m.detail < 2 else (0.0,):
                    bale(m, vec(x, y, 0.42 + 0.44 * row), Y, 0.29, 0.36 if m.detail < 2 else 0.72)
        return m
    for x, y in ((-0.72, 0), (0.0, 0.08), (0.72, 0)):
        tub(m, vec(x, y, 0), 0.34, 0.62)
    if m.detail < 3:
        # Buckets in a heap on a board over them.
        m.block(vec(0, 0, 0.67), X * 1.05, Y * 0.28, Z * 0.025, "planks", shade=(0.6, 0.85))
        for x, z in ((-0.5, 0), (0, 0), (0.5, 0), (-0.25, 0.27), (0.25, 0.27)):
            tub(m, vec(x, 0, 0.70 + z), 0.17, 0.27)
    return m


# As PARTS in castle.py, and after those in game_render's nature.rs.
YARD = {"house": (house, 4), "brazier": (brazier, 1), "stores": (stores, 3)}
