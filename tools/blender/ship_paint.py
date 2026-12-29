"""Paints what ships are made of, as layers of a texture array that repeat.

ships_color.ktx2: RGB = colour, A = how much the clan's colour dyes it.
ships_surface.ktx2: RG = slope of the surface, B = roughness, A = metal.
"""
import numpy as np

from atlas import smooth

N = 512
# The order is the layer number, which every vertex carries.
LAYERS = ("hull", "deck", "beam", "boards", "tiles", "sail", "banner", "iron", "rope", "shield", "plaster", "lacquer")
# Metres that one repeat covers.
METRES = {"hull": 2.4, "deck": 2.4, "beam": 1.6, "boards": 2.4, "tiles": 2.4, "iron": 2.4, "rope": 0.6, "plaster": 2.0, "lacquer": 1.0}


def tiling(cells, seed, n=N):
    """Smooth noise in 0..1 that repeats, with `cells` = (down, across) bumps."""
    g = np.random.default_rng(seed).random(cells)
    y, x = np.arange(n)[:, None] / n * cells[0], np.arange(n)[None] / n * cells[1]
    yi, xi = y.astype(int), x.astype(int)
    s = lambda t: t * t * (3 - 2 * t)
    fy, fx = s(y - yi), s(x - xi)
    at = lambda j, i: g[(yi + j) % cells[0], (xi + i) % cells[1]]
    return (at(0, 0) * (1 - fx) + at(0, 1) * fx) * (1 - fy) + (at(1, 0) * (1 - fx) + at(1, 1) * fx) * fy


class Layer:
    def __init__(self, color, rough, metal=0.0):
        self.v, self.u = np.mgrid[0:N, 0:N] / N
        self.color = np.ones((N, N, 3)) * color
        self.height = np.zeros((N, N))
        self.rough, self.metal, self.clan = (np.ones((N, N)) * k for k in (rough, metal, 0.0))

    def shade(self, f):
        self.color *= np.asarray(f)[..., None]

    def lay(self, where, color=None, rough=None, metal=None, clan=None):
        for name, value in (("rough", rough), ("metal", metal), ("clan", clan)):
            if value is not None:
                setattr(self, name, getattr(self, name) * (1 - where) + value * where)
        if color is not None:
            self.color = self.color * (1 - where[..., None]) + np.asarray(color) * where[..., None]

    def grain(self, seed, along_u=True, much=0.35):
        """Wood: fine streaks along the plank, with darker blotches."""
        fine, wide = ((128, 5), (24, 3)) if along_u else ((5, 128), (3, 24))
        g = tiling(fine, seed) * 0.6 + tiling(wide, seed + 1) * 0.4
        self.shade(1 - much / 2 + much * g)
        self.shade(0.86 + 0.28 * tiling((5, 5), seed + 2))
        self.height += 0.35 * g

    def planks(self, count, along_u=True, seed=0, gap=0.035, spread=0.22):
        """Seams between planks, each of a tone of its own."""
        t = (self.v if along_u else self.u) * count
        row, f = t.astype(int) % count, t % 1
        tone = np.random.default_rng(seed).uniform(1 - spread, 1 + spread * 0.6, count)
        self.shade(tone[row])
        seam = 1 - smooth(0, gap, np.minimum(f, 1 - f))
        self.shade(1 - 0.72 * seam)
        self.height -= 1.6 * seam
        return row, f

    def nails(self, rows, columns, size=0.006, color=(0.05, 0.045, 0.04), metal=0.6, lift=0.5):
        du = np.abs((self.u * columns) % 1 - 0.5) / columns
        dv = np.abs((self.v * rows) % 1 - 0.5) / rows
        head = 1 - smooth(size * 0.6, size, np.hypot(du, dv))
        self.lay(head, color, 0.55, metal)
        self.height += lift * head

    def surface(self, strength):
        gy = (np.roll(self.height, -1, 0) - np.roll(self.height, 1, 0)) * strength
        gx = (np.roll(self.height, -1, 1) - np.roll(self.height, 1, 1)) * strength
        slope = lambda g: np.clip(0.5 - g * 0.5, 0, 1)
        return np.dstack([slope(gx), slope(gy), np.clip(self.rough, 0, 1), np.clip(self.metal, 0, 1)])

    def image(self):
        return np.dstack([np.clip(self.color, 0, 1), np.clip(self.clan, 0, 1)])


def crest(p, x, y, r, tall=1.0):
    """A ring around three dots: nobody's crest in particular. 1 inside. Round
    on something `tall` times as high as it is wide."""
    u, v = p.u - x, (p.v - y) * tall
    d = np.hypot(u, v) / r
    ring = smooth(0.98, 0.94, d) * smooth(0.76, 0.80, d)
    dots = np.zeros((N, N))
    for k in range(3):
        a = 2 * np.pi * k / 3 + np.pi / 2
        dots = np.maximum(dots, smooth(0.31, 0.27, np.hypot(u - 0.36 * r * np.cos(a), v + 0.36 * r * np.sin(a)) / r))
    return np.maximum(ring, dots)


def hull():
    p = Layer((0.40, 0.29, 0.19), 0.80)
    p.grain(11)
    p.planks(4, seed=3)
    p.nails(4, 6)
    p.shade(0.80 + 0.35 * tiling((3, 9), 14))
    return p


def deck():
    p = Layer((0.56, 0.44, 0.30), 0.82)
    p.grain(21)
    p.planks(9, seed=5, gap=0.06, spread=0.16)
    p.nails(9, 3, 0.004)
    return p


def beam():
    p = Layer((0.31, 0.21, 0.13), 0.75)
    p.grain(31, much=0.5)
    return p


def boards():
    """A wall of upright boards behind two rails."""
    p = Layer((0.36, 0.25, 0.16), 0.80)
    p.grain(41, along_u=False)
    p.planks(8, along_u=False, seed=7, gap=0.05)
    for at in (0.16, 0.84):
        rail = smooth(0.045, 0.036, np.abs(p.v - at))
        p.lay(rail, (0.24, 0.16, 0.10))
        p.height += 1.4 * rail
    p.nails(2, 8, 0.005)
    return p


def tiles():
    p = Layer((0.20, 0.215, 0.235), 0.55)
    f, g = (p.u * 9) % 1, (p.v * 8) % 1
    ridge = np.sin(np.pi * f) ** 0.6
    p.shade(0.45 + 0.75 * ridge)
    lip = smooth(0.10, 0.0, 1 - g)
    p.shade(1 - 0.6 * lip)
    p.shade(0.82 + 0.36 * tiling((8, 9), 51))
    p.height += 1.8 * ridge + 0.8 * g
    return p


def sail():
    """Panels of cotton laced together, every third dyed, seen as a whole: u
    across the sail and v down it."""
    p = Layer((0.80, 0.75, 0.64), 0.92)
    t = p.u * 9
    k, f = t.astype(int), t % 1
    dyed = np.isin(k, (1, 4, 7)).astype(float)
    p.lay(dyed, (0.95, 0.95, 0.95), clan=1.0)
    seam = 1 - smooth(0.0, 0.05, np.minimum(f, 1 - f))
    lacing = (np.sin(p.v * 2 * np.pi * 60) > 0) * seam
    p.shade(1 - 0.45 * seam + 0.25 * lacing)
    p.shade(0.86 + 0.22 * tiling((7, 5), 61))
    p.shade(0.93 + 0.14 * tiling((256, 256), 62))
    p.height += 0.5 * tiling((6, 9), 63) - 0.7 * seam
    return p


def banner():
    p = Layer((0.92, 0.92, 0.92), 0.90)
    p.clan[:] = 1.0
    mark = crest(p, 0.5, 0.25, 0.34, 4.2)
    p.lay(mark, (0.90, 0.87, 0.80), clan=0.0)
    for at in (0.60, 0.72):
        p.lay(smooth(0.030, 0.024, np.abs(p.v - at)), (0.90, 0.87, 0.80), clan=0.0)
    p.shade(0.90 + 0.18 * tiling((9, 6), 71))
    p.height += 0.3 * tiling((128, 128), 72)
    return p


def iron():
    """Thin plates, lacquered black against the rust, which comes anyway."""
    p = Layer((0.085, 0.088, 0.095), 0.52, 0.65)
    fu, fv = (p.u * 4) % 1, (p.v * 4) % 1
    edge = 1 - smooth(0.0, 0.035, np.minimum(np.minimum(fu, 1 - fu), np.minimum(fv, 1 - fv)))
    tone = np.random.default_rng(8).uniform(0.75, 1.35, (4, 4))[(p.v * 4).astype(int), (p.u * 4).astype(int)]
    p.shade(tone)
    rust = smooth(0.52, 0.80, tiling((14, 11), 81) * 0.55 + tiling((40, 36), 82) * 0.3 + 0.25 * edge + 0.15 * fv)
    p.lay(rust * 0.75, (0.30, 0.125, 0.055), 0.88, 0.15)
    p.shade(1 - 0.6 * edge)
    p.height -= 1.4 * edge
    p.nails(16, 16, 0.0065, (0.13, 0.13, 0.135), 0.7, 0.9)
    return p


def rope():
    p = Layer((0.62, 0.51, 0.33), 0.95)
    twist = np.abs(np.sin(np.pi * (p.u * 6 + p.v * 6)))
    p.shade(0.55 + 0.55 * twist)
    p.height += 1.2 * twist
    return p


def shield():
    """One wooden shield, as it stands along the rail."""
    p = Layer((0.50, 0.38, 0.25), 0.80)
    p.grain(91, along_u=False)
    p.planks(3, along_u=False, seed=9, gap=0.03)
    p.lay(smooth(0.02, 0.0, np.minimum(np.minimum(p.u, 1 - p.u), np.minimum(p.v, 1 - p.v)) - 0.03), (0.13, 0.09, 0.06))
    p.lay(crest(p, 0.5, 0.36, 0.26) * 0.92, (0.95, 0.95, 0.95), clan=1.0)
    p.lay(smooth(0.05, 0.04, np.abs(p.v - 0.80)) * 0.92, (0.95, 0.95, 0.95), clan=1.0)
    p.shade(0.84 + 0.28 * tiling((9, 9), 92))
    return p


def plaster():
    p = Layer((0.78, 0.75, 0.68), 0.92)
    p.shade(0.84 + 0.24 * tiling((6, 5), 101))
    p.shade(0.95 + 0.10 * tiling((90, 90), 102))
    return p


def lacquer():
    p = Layer((0.42, 0.055, 0.035), 0.38)
    p.shade(0.86 + 0.24 * tiling((7, 7), 111))
    return p


def paint():
    """Colour and surface of every layer, 0..1."""
    made = [globals()[name]() for name in LAYERS]
    return [p.image() for p in made], [p.surface(0.9) for p in made]
