"""Paints the texture atlas that all soldiers and horses share.

color.ktx2: RGB = colour, A = how much of it is the clan's colour. There the
RGB is a neutral grey that the game multiplies with that colour, so both armies
share one texture.
surface.ktx2: RG = normal, B = roughness, A = metal.
"""
import numpy as np

W, H = 2048, 1024
# The texture is this much finer than the coordinates here, which the game's
# shader also uses.
FINE = 2
# Left, top, width, height in texels.
REGIONS = {
    "cuirass": (0, 0, 512, 384),
    "face": (512, 0, 256, 256),
    "flag": (768, 0, 256, 512),
    "lames": (512, 256, 256, 128),
    "hat": (0, 384, 512, 256),
    "sleeve": (512, 384, 256, 256),
    "hemp": (0, 640, 384, 256),
    "splints": (384, 640, 256, 256),
    "straw": (640, 640, 128, 128),
    "hand": (640, 768, 128, 128),
    "cord": (768, 512, 128, 64),
    "scabbard": (896, 512, 128, 64),
    "steel": (768, 576, 128, 64),
    "hilt": (896, 576, 128, 64),
    "iron": (768, 640, 128, 128),
    "wood": (896, 640, 128, 128),
    "shaft": (768, 768, 128, 128),
    "bow": (896, 768, 128, 128),
    "string": (640, 896, 64, 64),
    "brass": (704, 896, 64, 64),
    "feather": (768, 896, 64, 64),
    # Side 1's crest; the game lays it over side 0's on the flags.
    "coins": (0, 896, 128, 128),
    # Samurai and horses.
    "kabuto": (1024, 0, 512, 256),
    "gold": (1536, 0, 128, 128),
    "leather": (1664, 0, 128, 128),
    "odoshi": (1536, 128, 256, 128),
    "laced": (1024, 256, 512, 384),
    "menpo": (1536, 256, 256, 256),
    "samurai_flag": (1792, 0, 256, 512),
    "coat": (1536, 512, 256, 256),
    "gold_flag": (1792, 512, 256, 512),
    "horse": (1024, 640, 512, 384),
    "horse_hair": (1536, 768, 256, 128),
    "mane": (1536, 896, 256, 128),
    "foot": (832, 896, 192, 128),
    "saddle": (640, 960, 192, 64),
    # Monks.
    "robe": (128, 896, 256, 128),
    "cowl": (384, 896, 256, 128),
}

LACQUER = (0.115, 0.095, 0.092)
IRON = (0.27, 0.265, 0.26)
SKIN = (0.70, 0.50, 0.37)
rng = np.random.default_rng(1575)


def noise(h, w, cells, seed=0):
    """Smooth noise in 0..1 with about `cells` = (down, across) bumps."""
    g = np.random.default_rng(seed + cells[0] * 131 + cells[1]).random((cells[0] + 2, cells[1] + 2))
    y, x = np.linspace(0, cells[0], h)[:, None], np.linspace(0, cells[1], w)[None]
    yi, xi = y.astype(int), x.astype(int)
    s = lambda t: t * t * (3 - 2 * t)
    fy, fx = s(y - yi), s(x - xi)
    return (g[yi, xi] * (1 - fx) + g[yi, xi + 1] * fx) * (1 - fy) + (g[yi + 1, xi] * (1 - fx) + g[yi + 1, xi + 1] * fx) * fy


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


class Patch:
    """One region being painted. u runs right, v up."""

    def __init__(self, w, h, color, rough, metal=0.0):
        self.v, self.u = np.mgrid[0:h, 0:w].astype(float)
        self.u, self.v = (self.u + 0.5) / w, 1 - (self.v + 0.5) / h
        self.w, self.h = w, h
        self.color = np.ones((h, w, 3)) * color
        self.clan = np.zeros((h, w))
        self.height = np.zeros((h, w))  # in texels
        self.rough = np.ones((h, w)) * rough
        self.metal = np.ones((h, w)) * metal

    def noise(self, down, across, seed=0):
        return noise(self.h, self.w, (down, across), seed)

    def shade(self, f):
        self.color *= np.asarray(f)[..., None]

    def lay(self, where, color=None, rough=None, metal=None, clan=None):
        for name, value in (("rough", rough), ("metal", metal), ("clan", clan)):
            if value is not None:
                setattr(self, name, getattr(self, name) * (1 - where) + value * where)
        if color is not None:
            self.color = self.color * (1 - where[..., None]) + np.asarray(color) * where[..., None]


DUST = (0.34, 0.28, 0.20)


def bared(p, where, seed, much=0.8):
    """Lacquer rubbed through to the iron where it stands out, never evenly."""
    ragged = p.noise(70, 90, seed) * 0.6 + p.noise(14, 18, seed + 1) * 0.4
    on = smooth(0.0, 0.25, where - 0.35 - 0.75 * ragged) * much
    p.lay(on, IRON, 0.48, 0.75, 0.0)


def lacquer(p, wear=0.6):
    """Old lacquer over iron: uneven gloss, chipped here and there, scratched,
    and dull with dust that nobody has had time to wipe off."""
    p.shade(0.8 + 0.5 * p.noise(6, 8, 1))
    p.rough += (p.noise(24, 32, 2) - 0.5) * 0.16
    chips = smooth(0.80, 0.86, p.noise(40, 56, 3) * 0.6 + p.noise(9, 12, 4) * 0.4) * wear
    p.lay(chips, IRON, 0.55, 0.7)
    for seed, (down, across) in ((5, (7, 230)), (6, (190, 9))):
        scratch = smooth(0.90, 0.97, p.noise(down, across, seed)) * smooth(0.50, 0.70, p.noise(5, 6, seed + 2))
        p.lay(scratch * 0.75 * wear, IRON, 0.5, 0.5)
        p.height -= 0.8 * scratch
    dust = smooth(0.42, 0.85, p.noise(5, 7, 9) * 0.55 + p.noise(26, 34, 10) * 0.45)
    p.lay(dust * 0.34 * wear, DUST, 0.85, 0.0)


def crest(p, u0, v0, r, aspect):
    """Three stars, a crest that several clans used: one disc above two."""
    out = np.zeros_like(p.u)
    for k in range(3):
        a = np.pi / 2 + k * 2 * np.pi / 3
        d = np.hypot((p.u - u0) * aspect - np.cos(a) * r * 0.62, p.v - v0 - np.sin(a) * r * 0.62)
        out = np.maximum(out, 1 - smooth(r * 0.42, r * 0.46, d))
    return out


def cuirass(w, h):
    p = Patch(w, h, LACQUER, 0.38, 0.0)
    lacquer(p, 0.8)
    # Horizontal plates riveted together, each overlapping the one below.
    n = 6
    at = p.v * n
    f = at % 1
    p.height += 5.0 * f
    p.shade(0.72 + 0.28 * smooth(0.0, 0.16, f) + 0.25 * smooth(0.88, 0.97, f))
    rivets = np.zeros_like(p.u)
    for k in range(24):
        d = np.hypot((p.u - (k + 0.5) / 24) * w, (f - 0.80) * h / n)
        rivets = np.maximum(rivets, 1 - smooth(2.5, 3.6, d))
    p.height += 2.5 * rivets
    # Rust that rain has washed down from them.
    below = smooth(0.80, 0.70, f) * smooth(0.10, 0.55, f)
    streak = smooth(0.10, 0.02, np.abs((p.u * 24) % 1 - 0.5)) * below * smooth(0.45, 0.70, p.noise(6, 24, 12))
    p.lay(streak * 0.55, (0.26, 0.125, 0.065), 0.8, 0.1)
    p.lay(rivets * 0.8, IRON, 0.45, 0.8)
    # Dust lies where one plate laps over the next.
    p.lay(0.45 * smooth(0.16, 0.02, f) * p.noise(8, 20, 13), DUST, 0.9, 0.0)
    # The clan's crest in its colour on the chest, u = 0.5, and piping at the top.
    mon = crest(p, 0.5, 0.60, 0.17, 2.4)
    p.lay(mon, (0.86,) * 3, 0.5, 0.0, 1.0)
    p.lay(mon * smooth(0.60, 0.74, 0.55 * p.noise(110, 150, 14) + 0.45 * p.noise(22, 30, 16)) * 0.75, LACQUER, 0.5, 0.0, 0.0)
    bared(p, smooth(0.90, 0.985, f), 15)
    rim = smooth(0.955, 0.965, p.v)
    p.lay(rim, (0.7,) * 3, 0.8, 0.0, 1.0)
    return p


def lames(w, h):
    """One lame: lacquered scales, laced to the next with cords."""
    p = Patch(w, h, LACQUER, 0.40)
    lacquer(p, 0.5)
    p.height += 3 * smooth(0.0, 0.1, p.v) * (1 - smooth(0.9, 1.0, p.v))
    scale = np.abs((p.u * 14) % 1 - 0.5)
    p.height += 1.5 * smooth(0.5, 0.38, scale)
    p.shade(0.8 + 0.2 * smooth(0.5, 0.42, scale))
    cords = smooth(0.40, 0.35, np.abs((p.u * 7) % 1 - 0.5)) * smooth(0.18, 0.26, p.v)
    p.height += 3 * cords
    weave = 0.72 + 0.28 * ((p.v * 11 + np.abs((p.u * 14) % 1 - 0.5)) % 1)
    p.lay(cords, (0.88,) * 3, 0.85, 0.0, 1.0)
    p.color *= (1 - cords + cords * weave)[..., None]
    # Faded and frayed cords, no two alike.
    p.shade(1 - cords * (0.34 * p.noise(2, 14, 17) + 0.16 * p.noise(30, 60, 18)))
    p.lay(0.16 * cords * smooth(0.5, 0.8, p.noise(8, 14, 19)), DUST, 0.95, 0.0, 0.2)
    edge = 1 - smooth(0.05, 0.10, p.v)
    p.lay(edge, (0.45, 0.33, 0.14), 0.5, 0.4)
    bared(p, edge, 20, 0.6)
    return p


def cloth(w, h, color, clan, threads=64, seed=0, fold=1.0, relief=1.0):
    p = Patch(w, h, color, 0.92)
    p.clan += clan
    # Threads over and under one another, uneven as hand-spun ones are.
    threads = threads * 1.75
    x, y = p.u * threads * w / h, p.v * threads
    over = np.where((np.floor(x) + np.floor(y)) % 2, np.sin((x % 1) * np.pi), np.sin((y % 1) * np.pi))
    weave = (over * 2 - 1) * (0.6 + 0.8 * p.noise(60, 60, seed + 5))
    p.height += 0.55 * weave
    # Long folds that run slantwise, each kind in places of its own: where they
    # crossed, they would look like cracks.
    ways = ((1, 5, 0), (2, 4, 1), (1, 9, 2), (-1, 6, 3))
    here = np.array([p.noise(3, 3, seed + 50 + k) for _, _, k in ways]) ** 9
    here /= here.sum(0)
    folds = 0
    for (across, down, k), share in zip(ways, here):
        wander = 1.1 * p.noise(3, 3, seed + 30 + k) + 0.20 * p.noise(8, 8, seed + 40 + k)
        folds = folds + share * np.abs(np.sin(np.pi * (across * p.u + down * p.v + wander))) ** 0.8
    # They die out here and there.
    folds = 0.62 + (folds - 0.62) * fold * smooth(0.10, 0.60, p.noise(4, 5, seed + 60))
    p.height += relief * (18 * folds + 2.0 * p.noise(12, 16, seed + 7)) * h / 512
    p.shade((0.70 + 0.44 * folds) * (0.95 + 0.06 * weave))
    # Worn pale on the folds' backs, grubby here and there.
    pale = smooth(0.70, 0.95, folds) * smooth(0.35, 0.75, p.noise(20, 24, seed + 6))
    p.color += (0.10 * pale)[..., None]
    p.shade(1 - 0.22 * smooth(0.55, 0.85, p.noise(6, 7, seed + 11) * 0.6 + p.noise(22, 26, seed + 12) * 0.4))
    p.shade(0.91 + 0.18 * p.noise(18, 18, seed + 9))
    p.shade(0.96 + 0.08 * p.noise(150, 4, seed + 10))
    return p


def hemp(w, h):
    p = cloth(w, h, (0.40, 0.37, 0.31), 0.0, fold=0.75, relief=0.55)
    # Dust and mud from below.
    p.lay(0.55 * smooth(0.5, 0.0, p.v + 0.3 * p.noise(8, 20, 21)), (0.30, 0.235, 0.16))
    return p


def sleeve(w, h):
    return cloth(w, h, (0.70,) * 3, 1.0, seed=40, fold=0.85, relief=0.7)


def splints(w, h):
    """Kote and suneate: iron splints and mail sewn on cloth."""
    p = cloth(w, h, (0.20, 0.20, 0.23), 0.0, seed=60)
    p.height *= 0.4
    ring = np.sin(p.u * np.pi * 56) * np.sin(p.v * np.pi * 56)
    p.lay(smooth(0.0, 0.5, ring) * 0.55, IRON, 0.5, 0.8)
    bars = np.abs((p.u * 7) % 1 - 0.5)
    bar = smooth(0.30, 0.26, bars) * smooth(0.10, 0.13, p.v) * smooth(0.90, 0.87, p.v)
    p.height = p.height * (1 - bar) + bar * (8 + 4 * smooth(0.28, 0.10, bars))
    p.lay(bar, LACQUER, 0.38, 0.1)
    p.lay(bar * smooth(0.62, 0.8, p.noise(30, 40, 61)) * 0.7, IRON, 0.5, 0.7)
    bared(p, bar * smooth(0.10, 0.02, bars), 62, 0.7)
    p.lay(0.45 * smooth(0.45, 0.0, p.v + 0.3 * p.noise(9, 12, 64)), DUST, 0.9, 0.0)
    ties = np.maximum(smooth(0.045, 0.035, np.abs(p.v - 0.93)), smooth(0.045, 0.035, np.abs(p.v - 0.06)))
    p.lay(ties, (0.72,) * 3, 0.9, 0.0, 0.9)
    return p


def hat(w, h):
    """u runs around, v from the rim to the point."""
    p = Patch(w, h, LACQUER, 0.42)
    lacquer(p, 1.0)
    seam = np.abs((p.u * 6) % 1 - 0.5)
    p.height += 4 * smooth(0.5, 0.485, seam)
    p.shade(0.8 + 0.2 * smooth(0.5, 0.485, seam))
    # A band in the clan's colour inside the rim, and the crest in front.
    band = smooth(0.10, 0.12, p.v) * smooth(0.24, 0.22, p.v)
    p.lay(band, (0.80,) * 3, 0.45, 0.0, 1.0)
    p.lay(crest(p, 0.5, 0.46, 0.15, 3.0), (0.62, 0.47, 0.16), 0.4, 0.8, 0.0)
    bared(p, smooth(0.40, 0.49, seam), 70, 0.7)
    p.lay(smooth(0.055, 0.045, p.v), IRON, 0.45, 0.8)
    return p


def border(p, wide=0.095):
    """A broad pale border inside the hem, as wide along the top as at the
    sides. soldier_model.wesl knows how wide, to keep it."""
    edge = np.minimum(np.minimum(p.u, 1 - p.u), np.minimum(p.v, 1 - p.v) / 0.53)
    p.lay(smooth(0.020, 0.026, edge) * smooth(wide, wide - 0.006, edge), (0.86, 0.84, 0.77), None, None, 0.0)
    p.shade(1 - 0.30 * smooth(0.024, 0.016, edge) - 0.22 * smooth(0.010, 0.0, np.abs(edge - wide)))


def flag(w, h):
    p = cloth(w, h, (0.88,) * 3, 1.0, threads=110, seed=90, fold=0.45)
    p.height *= 0.35
    p.color = 0.55 * p.color + 0.45 * 0.80
    mon = crest(p, 0.5, 0.62, 0.155, 0.53)
    bar = smooth(0.155, 0.16, p.v) * smooth(0.225, 0.22, p.v)
    p.lay(np.maximum(mon, bar), (0.86, 0.84, 0.77), None, None, 0.0)
    border(p)
    return p


def coins(w, h):
    """Six coins. The clan channel says where they are."""
    p = Patch(w, h, (0.86, 0.84, 0.77), 0.9)
    for k in range(6):
        dx, dy = p.u - 0.20 - 0.30 * (k % 3), p.v - 0.34 - 0.32 * (k // 3)
        p.clan = np.maximum(p.clan, (1 - smooth(0.118, 0.134, np.hypot(dx, dy))) * smooth(0.034, 0.048, np.maximum(abs(dx), abs(dy))))
    return p


def straw(w, h):
    p = Patch(w, h, (0.50, 0.40, 0.22), 0.95)
    rope = np.sin((p.u * 9 + p.v * 14) * 2 * np.pi)
    p.height += 2 * rope
    p.shade(0.72 + 0.22 * rope + 0.2 * p.noise(12, 12, 100))
    return p


def grain(w, h, color, rough, seed, along=3):
    """Wood, its fibres along v."""
    p = Patch(w, h, color, rough)
    g = p.noise(along, 34, seed) * 0.6 + p.noise(along * 3, 60, seed + 1) * 0.4
    p.height += 1.5 * g
    p.shade(0.65 + 0.7 * g)
    return p


def shaft(w, h):
    """The spear's pole, lacquered reddish black, bound near the blade."""
    p = grain(w, h, (0.30, 0.175, 0.11), 0.45, 110)
    bands = smooth(0.90, 0.905, p.v) + smooth(0.02, 0.015, p.v)
    p.lay(np.clip(bands, 0, 1), (0.75,) * 3, 0.8, 0.0, 0.95)
    return p


def bow(w, h):
    """Bamboo and wood, black lacquer, wrapped with rattan."""
    p = grain(w, h, (0.12, 0.085, 0.07), 0.35, 120)
    wraps = smooth(0.42, 0.36, np.abs((p.v * 16) % 1 - 0.5) * 2) * (np.abs(p.v - 0.33) > 0.05)
    p.lay(wraps, (0.60, 0.47, 0.27), 0.7)
    p.lay((np.abs(p.v - 0.336) < 0.035).astype(float), (0.26, 0.13, 0.07), 0.8)
    return p


def plain(color, rough, metal=0.0, mottle=0.3, clan=0.0):
    def paint(w, h):
        p = Patch(w, h, color, rough, metal)
        p.shade(1 - mottle / 2 + mottle * p.noise(10, 10, int(sum(color) * 1000)))
        p.clan += clan
        return p

    return paint


def cord(w, h):
    p = plain((0.72,) * 3, 0.9, clan=1.0)(w, h)
    twist = np.sin((p.u * 40 + p.v * 3) * 2 * np.pi)
    p.height += 1.5 * twist
    p.shade(0.85 + 0.15 * twist)
    return p


def hilt(w, h):
    """Dark cord wound over ray skin."""
    p = Patch(w, h, (0.68, 0.62, 0.50), 0.8)
    cross = np.abs(((p.v * 5 + p.u * 2) % 1) - 0.5) + np.abs(((p.v * 5 - p.u * 2) % 1) - 0.5)
    wrap = smooth(0.28, 0.40, cross)
    p.height += 3 * wrap
    p.lay(wrap, (0.085, 0.08, 0.10), 0.85)
    return p


def kabuto(w, h):
    """u runs around the bowl, v from the rim to the top."""
    p = Patch(w, h, LACQUER, 0.30, 0.15)
    lacquer(p, 0.5)
    rib = np.abs((p.u * 24) % 1 - 0.5)
    p.height += 6 * smooth(0.40, 0.5, rib)
    p.shade(0.78 + 0.5 * smooth(0.40, 0.5, rib))
    rivet = smooth(0.30, 0.18, np.hypot(rib * 1.0, ((p.v * 7) % 1 - 0.5) * 0.8))
    p.height += 3 * rivet
    bared(p, smooth(0.36, 0.5, rib) * 0.95, 80, 0.7)
    p.lay(0.40 * smooth(0.20, 0.34, rib) * smooth(0.44, 0.36, rib) * p.noise(9, 12, 82), DUST, 0.9, 0.0)
    rim = np.maximum(smooth(0.10, 0.08, p.v), smooth(0.90, 0.92, p.v))
    p.lay(rim, (0.60, 0.44, 0.15), 0.35, 0.9)
    return p


def lacing(p, rows, cols, share):
    """Kebiki lacing: rows of plates all but hidden by upright cords."""
    f = (p.v * rows) % 1
    cord = np.abs((p.u * cols) % 1 - 0.5)
    on = smooth(0.46, 0.38, cord) * smooth(1 - share - 0.06, 1 - share, f)
    p.height += 4 * on * (1 - (cord * 2) ** 2) + 5 * f
    p.lay(on, (0.76,) * 3, 0.88, 0.0, 1.0)
    p.shade((0.62 + 0.38 * smooth(0, 0.25, f)) * (0.86 + 0.14 * np.cos(cord * 2 * np.pi) * on))
    # Sun, sweat and use: some cords pale, some dark, dust between the rows.
    p.shade(1 - on * (0.30 * p.noise(rows * 2, cols // 2, 84) + 0.18 * p.noise(rows * 9, cols, 85)))
    p.lay(on * 0.16 * smooth(0.50, 0.85, p.noise(rows * 2, 9, 86) * 0.6 + p.noise(rows * 7, 40, 87) * 0.4), DUST, 0.95, 0.0, 0.25)
    bared(p, (1 - on) * smooth(0.16, 0.02, f), 88, 0.6)
    # The knots that show between two rows.
    knots = smooth(0.15, 0.08, np.abs(f - 0.12)) * smooth(0.14, 0.08, np.abs((p.u * cols / 10) % 1 - 0.5) * 2)
    p.lay(knots * 0.55, (0.72, 0.66, 0.54), 0.85, 0.0, 0.0)
    return p


def odoshi(w, h):
    return lacing(Patch(w, h, LACQUER, 0.36, 0.1), 1, 26, 0.70)


def laced(w, h):
    """A samurai's cuirass: laced rows under a chest of black leather."""
    p = lacing(Patch(w, h, LACQUER, 0.36, 0.1), 7, 60, 0.70)
    chest = smooth(0.70, 0.71, p.v)
    p.lay(chest, LACQUER, 0.34, 0.05, 0.0)
    p.height = p.height * (1 - chest) + 6 * chest
    edge = smooth(0.012, 0.008, np.abs(p.v - 0.71)) + smooth(0.965, 0.975, p.v)
    p.lay(np.clip(edge, 0, 1), (0.62, 0.46, 0.16), 0.35, 0.9, 0.0)
    p.lay(crest(p, 0.5, 0.83, 0.085, 1.33 * 1.75), (0.66, 0.50, 0.18), 0.35, 0.9, 0.0)
    # Gilding goes first where hands and straps rub.
    p.lay(chest * smooth(0.60, 0.76, 0.55 * p.noise(110, 150, 90) + 0.45 * p.noise(22, 30, 91)) * 0.6, LACQUER, 0.6, 0.1, 0.0)
    return p


def samurai_flag(w, h):
    """A pale bar down the middle tells samurai from ashigaru."""
    p = cloth(w, h, (0.88,) * 3, 1.0, threads=110, seed=140, fold=0.45)
    p.height *= 0.35
    p.color = 0.55 * p.color + 0.45 * 0.80
    ring = np.hypot((p.u - 0.5) * 0.53, p.v - 0.74)
    pale = np.maximum(smooth(0.105, 0.10, ring) * smooth(0.062, 0.067, ring), smooth(0.07, 0.06, np.abs(p.u - 0.5)) * smooth(0.58, 0.57, p.v))
    p.lay(pale, (0.86, 0.84, 0.77), None, None, 0.0)
    border(p)
    return p


def gold_flag(w, h):
    """The general's: gold, with the crest in the clan's colour."""
    p = cloth(w, h, (0.80, 0.60, 0.16), 0.0, threads=110, seed=150, fold=0.45)
    p.height *= 0.35
    p.rough *= 0.6
    edge = np.minimum(np.minimum(p.u, 1 - p.u), np.minimum(p.v, 1 - p.v) / 0.53)
    p.lay(np.maximum(crest(p, 0.5, 0.60, 0.17, 0.53), smooth(0.095, 0.089, edge)), (0.86,) * 3, 0.8, 0.0, 1.0)
    return p


def coat(w, h):
    """Brocade in the clan's colour with a gold hem: surcoats."""
    p = cloth(w, h, (0.72,) * 3, 1.0, seed=160)
    p.height *= 0.5
    # Four petals.
    x, y = (p.u * 9) % 1 - 0.5, (p.v * 9 + 0.5 * (np.floor(p.u * 9) % 2)) % 1 - 0.5
    flower = smooth(0.03, -0.03, np.hypot(x, y) - 0.17 - 0.09 * np.cos(4 * np.arctan2(y, x)))
    p.lay(flower * 0.50, (0.62, 0.47, 0.18), 0.5, 0.5, 0.0)
    edge = np.minimum(np.minimum(p.u, 1 - p.u), np.minimum(p.v, 1 - p.v))
    p.lay(smooth(0.055, 0.045, edge), (0.64, 0.48, 0.17), 0.45, 0.7, 0.0)
    return p


def saddle(w, h):
    """A saddle cloth: woven lozenges in the clan's colour, and a gold hem. u
    runs round the horse."""
    p = cloth(w, h, (0.60,) * 3, 1.0, seed=170, relief=0.5)
    # As wide as high on the horse.
    x, y = p.u * 17, p.v * 9
    net = np.abs(np.abs((x + y) % 1 - 0.5) - 0.5), np.abs(np.abs((x - y) % 1 - 0.5) - 0.5)
    p.lay(smooth(0.12, 0.05, np.minimum(*net)) * 0.48, (0.62, 0.52, 0.30), 0.7, 0.2, 0.0)
    edge = np.minimum(np.minimum(p.u, 1 - p.u) * 1.9, np.minimum(p.v, 1 - p.v))
    p.lay(smooth(0.105, 0.085, edge), (0.50, 0.36, 0.13), 0.45, 0.6, 0.0)
    p.lay(smooth(0.020, 0.0, np.abs(edge - 0.135)), (0.50, 0.36, 0.13), 0.45, 0.6, 0.0)
    return p


def robe(w, h):
    """A monk's robe, dyed with ink and faded by the sun."""
    p = cloth(w, h, (0.150, 0.145, 0.165), 0.0, seed=200)
    p.lay(0.4 * smooth(0.25, 0.0, p.v + 0.2 * p.noise(6, 20, 201)), DUST, 0.95)
    return p


def cowl(w, h):
    """Bleached cloth."""
    return cloth(w, h, (0.80, 0.78, 0.72), 0.0, seed=220, fold=0.7)


def cloud(p, seed):
    """Smooth noise in 0..1 at points in space."""
    g = np.random.default_rng(seed).random((32, 32, 32))
    i = np.floor(p).astype(int)
    f = p - i
    f = f * f * (3 - 2 * f)
    out = 0
    for x in (0, 1):
        for y in (0, 1):
            for z in (0, 1):
                w = (f[:, 0] if x else 1 - f[:, 0]) * (f[:, 1] if y else 1 - f[:, 1]) * (f[:, 2] if z else 1 - f[:, 2])
                out = out + w * g[(i[:, 0] + x) % 32, (i[:, 1] + y) % 32, (i[:, 2] + z) % 32]
    return out


def sculpted(region, body, paint, base, metal=None):
    """Paints a sculpt by where each texel lies on it. `paint` returns colour,
    clan share, height and roughness for points, and perhaps what goes in the
    place of metal."""

    def of(w, h):
        p = Patch(w, h, base, 0.6)
        where, chart = body().paint(region, w, h)
        on = chart >= 0
        color, clan, height, rough, *metal = paint(where[on], cloud)
        p.color[on], p.clan[on], p.height[on], p.rough[on] = color, clan, height, rough
        if metal:
            p.metal[on] = metal[0]
        p.chart = chart
        return p

    return of


def flesh(region, body, paint, base=SKIN):
    def of(w, h):
        import horse as model
        import horse_body
        import man_body

        made = model.animal if body == "animal" else getattr(man_body, body)
        return sculpted(region, made, getattr(horse_body if body == "animal" else man_body, paint), base)(w, h)

    return of


def horse_hair(w, h):
    p = Patch(w, h, (0.085, 0.07, 0.06), 0.55)
    strands = p.noise(3, 60, 180) * 0.6 + p.noise(5, 110, 181) * 0.4
    p.height += 6 * strands
    p.shade(0.45 + 1.1 * strands)
    return p


def mane(w, h):
    """The hair of manes and tails, light enough for the game to dye it."""
    p = Patch(w, h, (0.66,) * 3, 0.58)
    strands = p.noise(3, 60, 180) * 0.6 + p.noise(5, 110, 181) * 0.4
    p.height += 6 * strands
    p.shade(0.55 + 0.80 * strands)
    return p


PAINT = {
    "kabuto": kabuto,
    "gold": plain((0.74, 0.55, 0.20), 0.30, 0.95, 0.2),
    "leather": plain((0.17, 0.095, 0.06), 0.78, mottle=0.6),
    "odoshi": odoshi,
    "laced": laced,
    "menpo": flesh("menpo", "mask", "paint_mask", (0.18, 0.06, 0.045)),
    "samurai_flag": samurai_flag,
    "coat": coat,
    "saddle": saddle,
    "gold_flag": gold_flag,
    "horse": flesh("horse", "animal", "paint", (0.6,) * 3),
    "foot": flesh("foot", "foot", "paint_foot"),
    "horse_hair": horse_hair,
    "mane": mane,
    "robe": robe,
    "cowl": cowl,
    "cuirass": cuirass,
    "face": flesh("face", "head", "paint_head"),
    "flag": flag,
    "coins": coins,
    "lames": lames,
    "hat": hat,
    "sleeve": sleeve,
    "hemp": hemp,
    "splints": splints,
    "straw": straw,
    "hand": flesh("hand", "fist", "paint_fist"),
    "cord": cord,
    "scabbard": plain((0.10, 0.06, 0.055), 0.25, mottle=0.5),
    "steel": plain((0.68, 0.69, 0.71), 0.22, 1.0, 0.15),
    "hilt": hilt,
    "iron": plain(IRON, 0.45, 0.9, 0.5),
    "wood": lambda w, h: grain(w, h, (0.36, 0.225, 0.13), 0.6, 130),
    "shaft": shaft,
    "bow": bow,
    "string": plain((0.72, 0.68, 0.58), 0.9),
    "brass": plain((0.62, 0.45, 0.19), 0.38, 0.95),
    "feather": plain((0.78, 0.74, 0.68), 0.9, mottle=0.9),
}


def paint(only=None):
    """(color, surface), each (H, W, 4) times FINE in 0..1; colour is sRGB."""
    from sculpt import spread

    color, surface = np.zeros((H * FINE, W * FINE, 4)), np.zeros((H * FINE, W * FINE, 4))
    color[..., :3], surface[...] = 0.2, (0.5, 0.5, 0.8, 0)
    for name, (x, y, w, h) in REGIONS.items():
        x, y, w, h = x * FINE, y * FINE, w * FINE, h * FINE
        p = PAINT[name](w, h)
        dy, dx = np.gradient(p.height)
        chart = getattr(p, "chart", None)
        if chart is not None:
            # Across the border of a chart lies some other part of the body.
            for by, axis in ((1, 0), (-1, 0), (1, 1), (-1, 1)):
                edge = np.roll(chart, by, axis) != chart
                (dy if axis == 0 else dx)[edge] = 0
            spread([p.color, p.clan, p.rough, p.metal], chart >= 0)
        # Rows run down the image, the normal's y up it. Heights are in units of
        # REGIONS, except that sculpts count the fine texels.
        fine = FINE if chart is None else 1
        n = np.dstack([-dx * fine, dy * fine, np.full((h, w), 2.2)])
        n /= np.linalg.norm(n, axis=2, keepdims=True)
        box = np.s_[y : y + h, x : x + w]
        color[box] = np.clip(np.dstack([p.color, p.clan]), 0, 1)
        surface[box] = np.clip(np.dstack([n[..., 0] * 0.5 + 0.5, n[..., 1] * 0.5 + 0.5, p.rough, p.metal]), 0.02, 1)
    surface[..., 3] = np.where(surface[..., 3] <= 0.021, 0, surface[..., 3])
    return color, surface


if __name__ == "__main__":
    import sys

    from PIL import Image

    c, s = paint()
    Image.fromarray((c[..., :3] * 255).astype("uint8")).save(sys.argv[1] + "/color.png")
    Image.fromarray((np.dstack([c[..., 3]] * 3) * 255).astype("uint8")).save(sys.argv[1] + "/clan.png")
    Image.fromarray((s[..., :3] * 255).astype("uint8")).save(sys.argv[1] + "/surface.png")
