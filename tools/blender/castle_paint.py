"""Paints what castles are made of, as layers of a texture array that repeat.

castle_color.ktx2: RGB = colour, A = how open to the sky (seams are not).
castle_normal.ktx2: RG = slope of the surface.
"""
import numpy as np

from atlas import smooth
from ship_paint import tiling

N = 1024
# Their order is the layer number; every vertex carries it, plus one. 0 there
# means the atlas of the plants. As in castle.wesl.
LAYERS = ("ishigaki", "tiles", "storey", "plaster", "planks", "stone", "trim")
# Metres that one repeat covers. Of a storey: four windows, and its height.
METRES = {"ishigaki": 8.0, "tiles": 4.2, "storey": 10.0, "plaster": 4.0, "planks": 3.0, "stone": 2.0, "trim": 4.2}
# What the last layer holds, in bands from the top: they repeat along u only.
BANDS = ("eave", "cap", "ridge", "rafters", "barge", "lattice", "iron", "lacquer")


def noise(cells, seed):
    return tiling(cells, seed, N)


class Layer:
    """v runs down, as in the file."""

    def __init__(self, color):
        self.v, self.u = (np.mgrid[0:N, 0:N] + 0.5) / N
        self.color = np.ones((N, N, 3)) * color
        # In metres, as is the slope that follows from it.
        self.height = np.zeros((N, N))
        self.open = np.ones((N, N))

    def shade(self, f):
        self.color *= np.asarray(f)[..., None]

    def lay(self, where, color):
        self.color = self.color * (1 - where[..., None]) + np.asarray(color) * where[..., None]

    def slopes(self, across, down):
        """`across`, `down`: metres that the texture covers."""
        gx = (np.roll(self.height, -1, 1) - np.roll(self.height, 1, 1)) / (2 * across / N)
        gy = (np.roll(self.height, -1, 0) - np.roll(self.height, 1, 0)) / (2 * down / N)
        return np.clip(0.5 - 0.5 * np.dstack([gx, gy]), 0, 1)

    def image(self):
        return np.dstack([np.clip(self.color, 0, 1), np.clip(self.open, 0, 1)])


def cells(u, v, across, down, seed, loose):
    """For stones packed `across` by `down`, in rough courses: the distance to
    the nearest seam, the stone's number, and where in it a place lies."""
    rng = np.random.default_rng(seed)
    first, second = np.full((N, N), 9.0), np.full((N, N), 9.0)
    which = np.zeros((N, N), int)
    du, dv = np.zeros((N, N)), np.zeros((N, N))
    for j in range(down):
        for i in range(across):
            x = i + 0.5 * (j % 2) + 0.5 + rng.uniform(-loose, loose)
            y = j + 0.5 + rng.uniform(-loose, loose) * 0.75
            # Mostly large, with small ones that fill what those leave.
            big = rng.uniform(0.92, 1.30) if rng.random() < 0.72 else rng.uniform(0.55, 0.75)
            a = (u * across - x + across / 2) % across - across / 2
            b = (v * down - y + down / 2) % down - down / 2
            # Between a round and a square neighbourhood: stones with corners.
            d = (np.abs(a) ** 2.6 + np.abs(b) ** 2.6) ** (1 / 2.6) / big
            near = d < first
            second = np.where(near, first, np.minimum(second, d))
            first = np.where(near, d, first)
            which = np.where(near, j * across + i, which)
            du, dv = np.where(near, a, du), np.where(near, b, dv)
    return second - first, which, du, dv


def ishigaki():
    """Boulders split and fitted without mortar, with small ones in the gaps."""
    p = Layer((0.405, 0.400, 0.380))
    bend = lambda s: (noise((14, 14), s) - 0.5) * 0.016 + (noise((40, 40), s + 1) - 0.5) * 0.006
    # An even number of courses, since every other one is shifted.
    across, down = 10, 14
    gap, which, du, dv = cells(p.u + bend(301), p.v + bend(303), across, down, 305, 0.36)
    rng = np.random.default_rng(307)
    count = across * down
    tone, warm = rng.uniform(0.70, 1.22, count)[which], rng.uniform(-1, 1, count)[which]
    p.shade(tone)
    p.color *= 1 + warm[..., None] * np.array((0.035, 0.005, -0.045))
    grain = noise((60, 60), 309) * 0.5 + noise((170, 170), 310) * 0.3 + noise((22, 22), 311) * 0.2
    p.shade(0.72 + 0.56 * grain)
    # Each leans its own way, is round at its edges and rough where it was split.
    lean = rng.uniform(-0.06, 0.06, (count, 2))
    face = smooth(0.0, 0.30, gap)
    p.height = 0.11 * face ** 0.7 + (lean[which, 0] * du + lean[which, 1] * dv) * face + 0.022 * (grain - 0.5)
    p.height += 0.05 * (noise((26, 26), 313) - 0.5) * face
    seam = 1 - smooth(0.005, 0.085, gap)
    p.shade(1 - 0.66 * seam)
    p.open = 1 - 0.75 * (1 - smooth(0.0, 0.20, gap))
    # Lichen, pale and in spots.
    spots = smooth(0.63, 0.72, noise((34, 34), 315) * 0.6 + noise((11, 11), 316) * 0.4) * (1 - seam)
    p.lay(0.40 * spots, (0.56, 0.56, 0.48))
    return p


def tiles():
    """Round tiles in columns over flat ones, each course lapping the next."""
    p = Layer((0.265, 0.275, 0.295))
    columns, rows = 14, 14
    x = (p.u * columns) % 1 - 0.5
    row = p.v * rows
    f = row % 1
    round_ = np.sqrt(np.clip(1 - (x / 0.27) ** 2, 0, 1))
    pan = np.abs(x) > 0.27
    # The lower end of every tile, down the slope, lies on the one below.
    p.height = 0.075 * round_ + np.where(pan, 0.10 * (np.abs(x) - 0.27) ** 2, 0) + 0.022 * f
    number = (row.astype(int) % rows) * columns + (p.u * columns).astype(int) % columns
    rng = np.random.default_rng(321)
    # Few are alike, and some were replaced.
    p.shade(np.where(rng.random(rows * columns) < 0.06, 1.28, rng.uniform(0.84, 1.12, rows * columns))[number])
    p.shade(0.80 + 0.40 * (noise((50, 50), 323) * 0.5 + noise((9, 9), 324) * 0.5))
    valley = smooth(0.10, 0.0, np.abs(np.abs(x) - 0.30))
    lap = smooth(0.10, 0.0, f)
    p.open = 1 - 0.50 * valley - 0.45 * lap
    p.shade(1 - 0.38 * valley - 0.35 * lap)
    moss = smooth(0.60, 0.74, noise((7, 7), 325) * 0.65 + noise((40, 40), 326) * 0.35) * (0.4 + 0.6 * pan)
    p.lay(0.35 * moss, (0.24, 0.26, 0.17))
    return p


def weathered(p, seed, much):
    """Rain takes dirt down from what is above: streaks from the top edge."""
    streak = noise((2, 90), seed) * 0.6 + noise((3, 34), seed + 1) * 0.4
    reach = smooth(0.0, 1.0, streak) * 0.55
    p.shade(1 - much * smooth(0.0, 0.10, reach - p.v + 0.12) * (0.5 + 0.5 * streak))


def plaster():
    p = Layer((0.800, 0.795, 0.765))
    p.shade(0.90 + 0.14 * noise((9, 9), 331) + 0.06 * noise((70, 70), 332))
    p.height = 0.010 * noise((24, 24), 333) + 0.004 * noise((90, 90), 334)
    # The dark under the roof ends within a hand; what drips goes on.
    p.shade(1 - 0.22 * smooth(0.06, 0.0, p.v))
    weathered(p, 335, 0.12)
    return p


def storey():
    """White plaster with barred windows over boards black with soot and lacquer."""
    p = Layer((0.800, 0.795, 0.765))
    up = 1 - p.v
    p.shade(0.90 + 0.14 * noise((9, 14), 341) + 0.06 * noise((60, 90), 342))
    p.height = 0.010 * noise((20, 40), 343)
    weathered(p, 345, 0.14)
    p.shade(1 - 0.30 * smooth(0.86, 1.0, up))
    p.open = 1 - 0.45 * smooth(0.84, 1.0, up)
    # Boards: level, each lapping the one below, held by battens.
    courses = 6
    below = smooth(0.392, 0.386, up)
    f = (up / 0.39 * courses) % 1
    course = np.clip((up / 0.39 * courses).astype(int), 0, courses - 1)
    tone = np.random.default_rng(347).uniform(0.75, 1.25, courses)[course]
    grain = noise((110, 8), 348) * 0.6 + noise((220, 20), 349) * 0.4
    board = np.array((0.135, 0.120, 0.112)) * (tone * (0.65 + 0.7 * grain) * (1 - 0.6 * smooth(0.12, 0.0, f)))[..., None]
    p.color = p.color * (1 - below[..., None]) + board * below[..., None]
    batten = smooth(0.060, 0.048, np.abs((p.u * 16) % 1 - 0.5)) * below
    p.lay(batten, (0.095, 0.085, 0.080))
    p.height = p.height * (1 - below) + below * (0.05 + 0.030 * (1 - f)) + 0.035 * batten
    # The rail between the two.
    rail = smooth(0.016, 0.012, np.abs(up - 0.400))
    p.lay(rail, (0.120, 0.100, 0.090))
    p.height += 0.05 * rail
    # Windows.
    x = (p.u * 4) % 1 - 0.5
    inside = lambda w, h: smooth(w, w - 0.012, np.abs(x)) * smooth(h, h - 0.008, np.abs(up - 0.640))
    frame, hole = inside(0.225, 0.150), inside(0.185, 0.122)
    bars = smooth(0.26, 0.20, np.abs((x / 0.37 * 6) % 1 - 0.5))
    p.lay(frame, (0.150, 0.125, 0.105))
    p.height = p.height * (1 - frame) + 0.045 * frame
    p.lay(hole, (0.030, 0.027, 0.025))
    p.height = p.height * (1 - hole) - 0.09 * hole
    p.lay(hole * bars, (0.50, 0.485, 0.45))
    p.height += 0.10 * hole * bars
    p.open *= 1 - 0.55 * hole * (1 - bars)
    # The sill keeps the plaster below it dry, and drips at its ends.
    drip = smooth(0.03, 0.0, np.abs(np.abs(x) - 0.215)) * smooth(0.40, 0.48, up) * smooth(0.50, 0.47, up)
    p.shade(1 - 0.18 * drip)
    return p


def planks():
    """Upright boards of a gate's leaves and a tower's breastwork."""
    p = Layer((0.300, 0.225, 0.160))
    count = 12
    f = (p.u * count) % 1
    number = (p.u * count).astype(int) % count
    grain = noise((7, 170), 351) * 0.55 + noise((16, 340), 352) * 0.45
    p.shade(np.random.default_rng(353).uniform(0.74, 1.20, count)[number] * (0.62 + 0.76 * grain))
    p.shade(0.88 + 0.24 * noise((5, 6), 354))
    seam = 1 - smooth(0.02, 0.08, np.minimum(f, 1 - f))
    p.shade(1 - 0.75 * seam)
    p.open = 1 - 0.7 * seam
    p.height = 0.006 * grain - 0.022 * seam
    return p


def stone():
    """One dressed stone, for kerbs, copings and corners: it has no seams."""
    p = Layer((0.430, 0.420, 0.390))
    chisel = noise((30, 30), 361) * 0.4 + noise((90, 90), 362) * 0.4 + noise((8, 8), 363) * 0.2
    p.shade(0.70 + 0.56 * chisel)
    p.height = 0.020 * chisel
    return p


def trim():
    """Edges and ornaments of roofs and gates, in bands. Along u they keep step
    with the columns of `tiles`."""
    p = Layer((0.265, 0.275, 0.295))
    grime = 0.78 + 0.30 * noise((40, 24), 371) + 0.14 * noise((110, 110), 372)
    band = np.clip((p.v * len(BANDS)).astype(int), 0, len(BANDS) - 1)
    f = p.v * len(BANDS) - band
    column = lambda n: (p.u * n) % 1 - 0.5
    color, height, light = p.color.copy(), np.zeros((N, N)), np.ones((N, N))

    def put(name, c, h, o):
        nonlocal color, height, light
        here = band == BANDS.index(name)
        color = np.where(here[..., None], c, color)
        height, light = np.where(here, h, height), np.where(here, o, light)

    grey = np.ones((N, N, 3)) * np.array((0.265, 0.275, 0.295))
    lay = lambda base, where, c: base * (1 - where[..., None]) + np.asarray(c) * where[..., None]
    # The round ends of the tiles, each with a crest, and the lips between them.
    x = column(14)
    r = np.hypot(x * 0.30, (f - 0.46) * 0.26)
    disc = smooth(0.098, 0.088, r)
    rim = smooth(0.014, 0.006, np.abs(r - 0.080))
    boss = smooth(0.034, 0.026, r)
    lip = smooth(0.62, 0.58, f - 0.35 * (0.5 - np.abs(x)) + 0.10) * smooth(0.0, 0.06, f)
    c = lay(grey * 0.30, lip, (0.215, 0.225, 0.245))
    c = lay(c, disc, (0.300, 0.310, 0.330)) * (1 + 0.45 * np.maximum(rim, boss) * disc - 0.25 * disc * (1 - rim) * (1 - boss))[..., None]
    put("eave", c, 0.03 * lip + 0.05 * disc + 0.02 * np.maximum(rim, boss) * disc, 0.55 + 0.45 * np.maximum(disc, lip))
    # A row of half-round tiles end to end.
    joint = smooth(0.06, 0.02, np.abs(column(14)))
    bow = np.sqrt(np.clip(1 - (2 * f - 1) ** 2, 0, 1))
    put("cap", grey * (1.06 - 0.45 * joint)[..., None], 0.03 * bow - 0.02 * joint, 1 - 0.4 * joint)
    # Flat tiles in courses with plaster in between.
    courses = 5
    g = (f * courses) % 1
    n = np.floor(f * courses)
    split = smooth(0.05, 0.02, np.abs((p.u * 14 + 0.5 * (n % 2)) % 1 - 0.5))
    mortar = smooth(0.70, 0.78, g)
    c = lay(grey * (1.0 - 0.45 * split - 0.25 * smooth(0.15, 0.0, g))[..., None], mortar, (0.62, 0.615, 0.59))
    put("ridge", c, 0.03 * (1 - mortar), 1 - 0.35 * split * (1 - mortar) - 0.15 * mortar)
    # Seen from below, from the edge (top) to the wall: plastered rafters.
    beam = smooth(0.24, 0.20, np.abs(column(14)))
    c = lay(np.ones((N, N, 3)) * np.array((0.20, 0.195, 0.19)), beam, (0.74, 0.735, 0.71)) * (1 - 0.45 * f)[..., None]
    put("rafters", c, 0.06 * beam, (0.45 + 0.55 * beam) * (1 - 0.4 * f))
    # A plastered board with two mouldings.
    line = np.maximum(smooth(0.035, 0.015, np.abs(f - 0.30)), smooth(0.035, 0.015, np.abs(f - 0.84)))
    put("barge", np.ones((N, N, 3)) * np.array((0.80, 0.795, 0.765)) * (1 - 0.55 * line)[..., None], 0.02 * (f < 0.30) + 0.012 * (f < 0.84), 1 - 0.3 * line)
    # Black laths, crossed, over boards.
    laths = np.maximum(smooth(0.24, 0.18, np.abs(column(28))), smooth(0.24, 0.18, np.abs((f * 4) % 1 - 0.5)))
    put("lattice", lay(np.ones((N, N, 3)) * 0.040, laths, (0.135, 0.120, 0.112)), 0.04 * laths, 0.5 + 0.5 * laths)
    # A strap with studs.
    stud = smooth(0.13, 0.10, np.hypot(column(14) * 0.30, (f - 0.5) * 0.30) / 0.75)
    edge = smooth(0.10, 0.05, np.minimum(f, 1 - f))
    put("iron", np.ones((N, N, 3)) * np.array((0.115, 0.115, 0.125)) * (1 + 0.7 * stud - 0.3 * edge)[..., None], 0.04 * stud, 1 - 0.3 * edge)
    # Black lacquer with fittings of gilt.
    fitting = smooth(0.30, 0.28, np.abs(column(2)) * 2.0) * smooth(0.5, 0.46, np.abs(f - 0.5))
    fitting *= 1 - 0.6 * smooth(0.02, 0.0, np.abs(np.abs(column(2)) - 0.09))
    put("lacquer", lay(np.ones((N, N, 3)) * np.array((0.075, 0.062, 0.058)), fitting, (0.62, 0.44, 0.16)), 0.01 * fitting, np.ones((N, N)))
    p.color, p.height, p.open = color, height, light
    p.shade(grime)
    return p


def paint():
    """The layers, and the metres each covers across and down."""
    size = lambda name: (METRES[name], 3.6 if name == "storey" else METRES[name])
    return [(globals()[name](), size(name)) for name in LAYERS]
