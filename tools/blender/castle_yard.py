"""What stands in the baileys of a castle: halls, barracks, storehouses, stables
and powder stores, fire baskets, and what a garrison keeps at hand. Made like the
parts in castle.py. They face +y, z = 0 is the ground. The buildings are pieces
of the castle: sim_core's `Building::make` says how many cells each has and how
high it is. Of the rest game_render's bailey.rs knows how much room it needs."""
import math

import numpy as np

from buildings import X, Y, pole, walls
from castle import Plant
from castle_debris import DEBRIS, lump
from castle_roof import SIDES, gable, hip_and_gable, straight, sweep, trim, wavy
from castle_ruin import embers, frame, wreck
from castle_wear import hollow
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


def powder(m):
    """An enshogura: low, its thick walls on fitted stones, no window, a door with
    straps of iron, and a bank of earth round it that is open to the front."""
    w, d = 2.5, 2.2
    m.block(vec(0, 0, 0.65), X * (w + 0.22), Y * (d + 0.22), Z * 0.75, "ishigaki", shade=(0.7, 0.9))
    walls(m, w, d, 1.35, 3.2, "white")
    hip_and_gable(m, (w + 1.05, d + 1.05), 2.98, (w - 0.9, d - 0.9), 3.95, 4.95, (w, d, 3.18), curl=0.25, over=0.35)
    door(m, 0, d + 0.24, 0.1, 0.72, 1.9)
    if m.detail < 3:
        for z in (0.45, 1.05, 1.65):
            c = vec(0, d + 0.34, z)
            trim(m, c - X * 0.70 - Z * 0.08, c + X * 0.70 - Z * 0.08, c + X * 0.70 + Z * 0.08, c - X * 0.70 + Z * 0.08, "iron", Y, passes=SEEN)
        # Red posts and a rope: no fire beyond here.
        for s in (1, -1):
            m.block(vec(s * 1.5, d + 1.35, 0.85), X * 0.07, Y * 0.07, Z * 0.85, "vermilion", shade=(0.75, 1.0))
        pole(m, vec(-1.5, d + 1.35, 1.5), vec(0, d + 1.35, 1.32), 0.035, "straw_rope", 4)
        pole(m, vec(0, d + 1.35, 1.32), vec(1.5, d + 1.35, 1.5), 0.035, "straw_rope", 4)
    bank(m)


def bank(m):
    """The earth round a powder store, that sends the blast upwards."""
    low, high, tall = 3.85, 3.25, 1.05
    runs = [(vec(1, 1, 0), vec(1, -1, 0)), (vec(1, -1, 0), vec(-1, -1, 0)), (vec(-1, -1, 0), vec(-1, 1, 0))]
    bump = lambda e: Z * tall * (0.9 + 0.12 * math.sin(5 * e[0] + 3 * e[1]))
    for a, b in runs:
        n = m.pick(5, 4, 2, 1)
        for k in range(n):
            p, q = a + (b - a) * k / n, a + (b - a) * (k + 1) / n
            m.panel(q * low, p * low, p * high + bump(p), q * high + bump(q), "soil", shade=(0.75, 0.95))
            m.panel(p * 2.85, q * 2.85, q * high + bump(q), p * high + bump(p), "soil", shade=(0.55, 0.9))
    for s in (1, -1):
        # Its ends, on either side of the door.
        e = vec(s, 1, 0)
        a, b, top = vec(s * low, high, 0), vec(s * 2.85, high, 0), vec(s * high, high, 0) + bump(e)
        foot = vec(s * high, high + 1.1, 0)
        for p, q in ((a, foot), (foot, b)):
            p, q = (p, q) if s > 0 else (q, p)
            m.panel(p, q, top, top, "soil", shade=(0.7, 0.9), normal=unit(vec(0.2 * s, 1, 0.8)))


# Half widths and depths of the five, how high their floors and eaves lie, and
# their ridges.
SIZES = ((6.9, 2.4, 0.35, 3.3, 5.35), (2.9, 2.3, 0.55, 4.6, 6.5), (5.6, 2.3, 0.05, 2.7, 4.5), (7.6, 4.6, 0.78, 3.9, 7.2), (2.5, 2.2, 0.4, 3.1, 4.95))
# What they can be, in the order of `House` in game_render's castle.rs.
STATES = ("whole", "shot", "burning", "burnt out", "shot down", "burnt down")


def holes(which):
    """What the fire has opened in a house that still stands."""
    w, d, low, eave, _ = SIZES[which]
    roof = eave + 0.9
    out = [(vec(0.35 * w, 0.55 * d, roof), 1.5), (vec(-0.55 * w, -0.5 * d, roof), 1.3), (vec(-0.15 * w, 0.1, roof + 0.7), 1.0)]
    out += [(vec(0.55 * w, d, (low + eave) / 2), 0.95), (vec(-w, -0.2 * d, (low + eave) / 2 + 0.3), 0.9)]
    if which == 3:
        out += [(vec(-0.6 * w, 0.8 * d, 4.6), 1.7), (vec(0.1 * w, -0.6 * d, 5.6), 1.6)]
    return out


def shot_through(which):
    """What guns have: fewer holes, and lower."""
    w, d, low, eave, _ = SIZES[which]
    out = [(vec(0.45 * w, d, (low + eave) / 2 + 0.2), 1.05), (vec(-0.5 * w, d, eave), 0.95), (vec(w, 0.25 * d, (low + eave) / 2), 0.9)]
    out += [(vec(0.15 * w, 0.6 * d, eave + 0.9), 1.2), (vec(-0.3 * w, -d, (low + eave) / 2), 1.0)]
    if which == 3:
        out += [(vec(0.5 * w, d + 1.2, 4.2), 1.5), (vec(-0.7 * w, -0.3 * d, 5.0), 1.4)]
    return out


def shell(m, which, seed):
    """Burnt out: the frame stands for a few moments yet."""
    w, d, low, eave, ridge = SIZES[which]
    if which == 4:
        m.block(vec(0, 0, 0.65), X * (w + 0.22), Y * (d + 0.22), Z * 0.75, "ishigaki", shade=(0.25, 0.45))
        bank(m)
        low = 1.4
    else:
        plinth(m, w + 0.3, d + 0.3, max(low, 0.2))
    clay = which in (1, 4)
    embers(m, w, d, max(low, 0.2), seed)
    frame(m, w, d, max(low, 0.2), eave, ridge, seed, 0.75 if clay else 0.05 if which == 2 else 0.35, "white" if clay else "planks", over=0.95, hip=1.9 if which == 3 else 0.0)


def remains(m, which, seed):
    """What a fire leaves: the stones it stood on, stumps of wall, posts, and the
    roof in a heap of tiles and beams between them."""
    w, d, low, eave, _ = SIZES[which]
    r = np.random.default_rng(70 + seed)
    plinth(m, w + 0.3, d + 0.3, max(low, 0.2))
    floor = max(low, 0.2)
    clay = which in (1, 4)
    if which == 4:
        bank(m)
    for a, b in SIDES:
        a, b = vec(a[0] * w, a[1] * d, floor), vec(b[0] * w, b[1] * d, floor)
        parts = max(2, round(np.linalg.norm(b - a) / m.pick(0.7, 1.1, 2.2, 4.0)))
        # Walls of clay outlast the fire; those of boards don't.
        high = 2.3 if clay else 0.9
        tops = [floor * 0 + max(0.1, high * (0.55 + 0.45 * math.sin(0.9 * k * 7 / parts + seed + a[0])) + r.uniform(-0.25, 0.25)) for k in range(parts + 1)]
        for k in range(parts):
            p, q = a + (b - a) * k / parts, a + (b - a) * (k + 1) / parts
            n = unit(np.cross(b - a, Z))
            for s in (1, -1):
                f = [p + n * 0.09 * s, q + n * 0.09 * s, q + n * 0.09 * s + Z * tops[k + 1], p + n * 0.09 * s + Z * tops[k]]
                if s < 0:
                    f = [f[1], f[0], f[3], f[2]]
                m.panel(*f, "white" if clay else "planks", shade=(0.50, 0.16) if clay else (0.42, 0.14))
            m.panel(p + n * 0.09 + Z * tops[k], q + n * 0.09 + Z * tops[k + 1], q - n * 0.09 + Z * tops[k + 1], p - n * 0.09 + Z * tops[k], "mud_wall", uv=(0, 0, 1, 0.1), shade=(0.2, 0.2), normal=Z)
    for x in np.linspace(-w, w, 6 if w > 4 else 3):
        for y in (-d, 0, d) if which == 3 else (-d, d):
            tall = r.uniform(0.3, 1.0) ** 1.4 * (eave - low)
            lean = vec(r.uniform(-0.16, 0.16), r.uniform(-0.16, 0.16), 1)
            m.block(vec(x, y, floor) + lean * tall / 2, X * 0.10, Y * 0.10, lean * tall / 2, "beam", shade=(0.28, 0.16))
    # The heap, higher towards the middle.
    hump = lambda x, y: floor + (1.15 if which == 3 else 0.85) * max(0, 1 - (x / w) ** 2) ** 0.7 * max(0, 1 - (y / d) ** 2) ** 0.7 * (0.8 + 0.25 * math.sin(1.7 * x + 2.3 * y + seed))
    i, j = m.pick(12, 8, 5, 3), m.pick(6, 4, 3, 2)
    for a in range(i):
        for b in range(j):
            at = lambda u, v: vec(w * 0.94 * (2 * u / i - 1), d * 0.92 * (2 * v / j - 1), hump(w * 0.94 * (2 * u / i - 1), d * 0.92 * (2 * v / j - 1)))
            dark = r.uniform(0.16, 0.36)
            m.panel(at(a, b), at(a + 1, b), at(a + 1, b + 1), at(a, b + 1), "soil" if r.uniform() < 0.35 else "dark", shade=(dark, dark * 1.25))
    for _ in range(int(m.pick(46, 24, 9, 0) * (1.5 if which == 3 else 1))):
        x, y, t = r.uniform(-w, w) * 0.95, r.uniform(-d, d) * 1.1, r.uniform(0, math.pi)
        u = unit(vec(math.cos(t), math.sin(t), r.uniform(-0.45, 0.45)))
        v = unit(np.cross(Z, u))
        m.block(vec(x, y, (hump(x, y) if abs(y) < d else 0.0) + 0.05), u * 0.17, v * 0.15, np.cross(u, v) * 0.03, "tiles", shade=(0.35, 0.75))
    for _ in range(int(m.pick(17, 11, 6, 3) * (1.5 if which == 3 else 1))):
        x, y, t, long = r.uniform(-w, w) * 0.75, r.uniform(-d, d) * 0.7, r.normal(math.pi / 2, 0.7), r.uniform(0.7, 2.1)
        along = vec(math.cos(t), math.sin(t), r.uniform(-0.25, 0.45)) * long
        side = unit(np.cross(along, Z))
        m.block(vec(x, y, hump(x, y) + 0.18 + abs(along[2]) * 0.5), side * 0.08, unit(np.cross(side, along)) * 0.09, along, "beam", shade=(0.16, 0.30), bottom=True)
    if clay and m.detail < 2:
        for _ in range(14):
            a = r.uniform(0, math.tau)
            lump(m, vec(math.cos(a) * (w + r.uniform(0.2, 0.9)), math.sin(a) * (d + r.uniform(0.2, 0.9)), 0.08), r, r.uniform(0.1, 0.26), "white", (0.4, 0.7))


def house(detail, seed):
    """Seeds: barracks, storehouse, stable, hall, powder store; then all five in
    each of the other `STATES`."""
    m = Plant(detail, seed)
    which, state = (seed - 1) % len(SIZES), STATES[(seed - 1) // len(SIZES)]
    w, d, low, eave, _ = SIZES[which]
    if state == "burnt down":
        remains(m, which, seed)
        return m
    if state == "burnt out":
        shell(m, which, seed)
        return m
    if state == "shot down":
        plinth(m, w + 0.3, d + 0.3, max(low, 0.2))
        if which == 4:
            bank(m)
        wreck(m, w, d, 0.48 * eave if which != 3 else 2.3, seed, "planks" if which == 2 else "white", max(low, 0.2))
        return m
    if state != "whole":
        m.charred = state == "burning"
        m.holes = holes(which) if m.charred else shot_through(which)
        if which != 2:
            hollow(m, w, d, low, eave)
    (barracks, storehouse, stable, hall, powder)[which](m)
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
    """Seeds: spears and shields in racks, bales of rice, tubs of water against
    fire, split wood under a little roof, a war drum on its stand, sheaves of arrows."""
    m = Plant(detail, seed)
    if seed == 4:
        for x in (-1.5, 1.5):
            for y, tall in ((-0.45, 1.35), (0.45, 1.65)):
                m.block(vec(x, y, tall / 2), X * 0.05, Y * 0.05, Z * tall / 2, "beam", shade=(0.5, 0.8))
        m.panel(vec(1.75, 0.75, 1.72), vec(-1.75, 0.75, 1.72), vec(-1.75, -0.75, 1.32), vec(1.75, -0.75, 1.32), "planks", shade=(0.6, 0.85), normal=Z)
        r = np.random.default_rng(44)
        rows, each = m.pick(5, 5, 1, 1), m.pick(13, 9, 1, 1)
        if m.detail > 1:
            m.block(vec(0, 0, 0.5), X * 1.4, Y * 0.35, Z * 0.5, "rings", shade=(0.4, 0.7))
        else:
            for j in range(rows):
                for k in range(each):
                    x = -1.35 + 2.7 * (k + 0.5) / each
                    c, g = vec(x, r.uniform(-0.05, 0.05), 0.11 + 0.2 * j), r.uniform(0.07, 0.10)
                    m.block(c, X * 1.35 / each * 0.92, Y * 0.36, Z * g, "rings", shade=(r.uniform(0.45, 0.6), r.uniform(0.7, 0.95)))
        return m
    if seed == 5:
        for x in (-0.55, 0.55):
            m.block(vec(x, 0, 0.06), X * 0.07, Y * 0.42, Z * 0.06, "beam", shade=(0.6, 0.8))
            m.block(vec(x, 0, 0.75), X * 0.05, Y * 0.06, Z * 0.72, "vermilion", shade=(0.7, 0.95))
        m.block(vec(0, 0, 1.50), X * 0.85, Y * 0.06, Z * 0.05, "vermilion", shade=(0.7, 0.95), bottom=True)
        c, n = vec(0, 0, 0.88), m.pick(14, 10, 7, 5)
        m.limb([c - Y * 0.36, c - Y * 0.20, c + Y * 0.20, c + Y * 0.36], [0.36, 0.43, 0.43, 0.36], "vermilion", n, SEEN_AND_SHADOW, (0, 0), (0.55, 0.55))
        for s in (1, -1):
            m.disc(c + Y * 0.362 * s, X * 0.35, Z * 0.35 * -s, "hide", n, 0.95)
        return m
    if seed == 6:
        m.block(vec(0, 0, 0.10), X * 1.2, Y * 0.35, Z * 0.10, "planks", shade=(0.5, 0.75))
        for k in range(m.pick(6, 5, 3, 1)):
            x = -1.0 + 2.0 * k / max(m.pick(6, 5, 3, 1) - 1, 1)
            m.limb([vec(x, 0, 0.2), vec(x, -0.05, 0.62), vec(x, -0.10, 1.02)], [0.10, 0.07, 0.13], "straw_rope", m.pick(7, 5, 4, 3), SEEN_AND_SHADOW, (0, 0), (0.55, 0.85))
            if m.detail < 2:
                # Their feathers.
                m.core([(vec(x, -0.10, 1.00), 0.13, 0.13), (vec(x, -0.12, 1.20), 0.15, 0.15), (vec(x, -0.12, 1.20), 0, 0)], "white", 6, SEEN, 0, 0.8, leaf=0)
        m.block(vec(0, -0.12, 0.70), X * 1.2, Y * 0.03, Z * 0.04, "beam", shade=(0.6, 0.8), bottom=True)
        return m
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


def bucket(detail, seed):
    """A pail of water, hung from its handle at the origin."""
    m = Plant(detail, seed)
    tub(m, vec(0, 0, -0.42), 0.15, 0.24)
    if m.detail < 2:
        for s in (1, -1):
            pole(m, vec(s * 0.14, 0, -0.20), vec(0, 0, 0), 0.008, "straw_rope", 4)
    return m


# As PARTS in castle.py, and after those in game_render's nature.rs.
YARD = {"house": (house, len(SIZES) * len(STATES)), "brazier": (brazier, 1), "stores": (stores, 6), **DEBRIS, "bucket": (bucket, 1)}
