"""Paints the texture atlas that all soldiers and horses share.

color.ktx2: RGB = colour, A = how much of it is the clan's colour. There the
RGB is a neutral grey that the game multiplies with that colour, so both armies
share one texture.
surface.ktx2: RG = normal, B = roughness, A = metal.
"""
import numpy as np

W, H = 2048, 1024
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


def lacquer(p, wear=0.6):
    """Old lacquer over iron: uneven gloss, chipped here and there."""
    p.shade(0.8 + 0.5 * p.noise(6, 8, 1))
    p.rough += (p.noise(24, 32, 2) - 0.5) * 0.16
    chips = smooth(0.80, 0.86, p.noise(40, 56, 3) * 0.6 + p.noise(9, 12, 4) * 0.4) * wear
    p.lay(chips, IRON, 0.55, 0.7)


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
    p.lay(rivets * 0.8, IRON, 0.45, 0.8)
    # The clan's crest in its colour on the chest, u = 0.5, and piping at the top.
    mon = crest(p, 0.5, 0.60, 0.17, 2.4)
    p.lay(mon, (0.86,) * 3, 0.5, 0.0, 1.0)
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
    cords = smooth(0.34, 0.28, np.abs((p.u * 7) % 1 - 0.5)) * smooth(0.24, 0.32, p.v)
    p.height += 3 * cords
    weave = 0.72 + 0.28 * ((p.v * 11 + np.abs((p.u * 14) % 1 - 0.5)) % 1)
    p.lay(cords, (0.80,) * 3, 0.85, 0.0, 0.95)
    p.color *= (1 - cords + cords * weave)[..., None]
    edge = 1 - smooth(0.05, 0.10, p.v)
    p.lay(edge, (0.45, 0.33, 0.14), 0.5, 0.4)
    return p


def cloth(w, h, color, clan, threads=64, seed=0):
    p = Patch(w, h, color, 0.92)
    p.clan += clan
    weave = np.sin(p.u * np.pi * threads * w / h) * np.sin(p.v * np.pi * threads)
    p.height += 0.5 * weave
    folds = p.noise(5, 12, seed + 7) * 0.6 + p.noise(9, 26, seed + 8) * 0.4
    p.height += 16 * folds
    p.shade((0.68 + 0.55 * folds) * (0.95 + 0.05 * weave))
    p.shade(0.88 + 0.24 * p.noise(18, 18, seed + 9))
    return p


def hemp(w, h):
    p = cloth(w, h, (0.36, 0.33, 0.28), 0.0)
    # Dust and mud from below.
    p.lay(0.55 * smooth(0.5, 0.0, p.v + 0.3 * p.noise(8, 20, 21)), (0.30, 0.235, 0.16))
    return p


def sleeve(w, h):
    return cloth(w, h, (0.62,) * 3, 1.0, seed=40)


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
    p.lay(bar * smooth(0.66, 0.8, p.noise(30, 40, 61)) * 0.7, IRON, 0.5, 0.7)
    ties = np.maximum(smooth(0.045, 0.035, np.abs(p.v - 0.93)), smooth(0.045, 0.035, np.abs(p.v - 0.06)))
    p.lay(ties, (0.72,) * 3, 0.9, 0.0, 0.9)
    return p


def face_u(t):
    """Where the angle t (-pi..pi, 0 forward) lies across a face region: the
    front gets more of the texels than the back of the head."""
    s = np.asarray(t) / np.pi
    return 0.5 + 0.5 * (1.6 * s - 0.6 * s * np.abs(s))


def face_angle(u):
    q = np.clip((u - 0.5) * 2, -1, 1)
    return np.pi * np.sign(q) * (1.6 - np.sqrt(2.56 - 2.4 * np.abs(q))) / 1.2


def face(w, h):
    """u = 0.5 faces forward; the eyes lie half way up the skull."""
    p = Patch(w, h, SKIN, 0.62)
    p.shade(0.90 + 0.2 * p.noise(10, 14, 80))
    x = face_angle(p.u)
    eye_v = 0.12 + 0.88 * (0.098 + 0.012) / 0.21
    dot = lambda cx, cy, rx, ry: np.exp(-(((x - cx) / rx) ** 2 + ((p.v - cy) / ry) ** 2))
    for s in (1, -1):
        p.shade(1 - 0.42 * dot(s * 0.40, eye_v + 0.005, 0.26, 0.055))
        lid = smooth(1.0, 0.6, ((x - s * 0.40) / 0.17) ** 2 + ((p.v - eye_v) / 0.020) ** 2)
        p.lay(lid, (0.62, 0.58, 0.52), 0.35)
        p.lay(smooth(1.0, 0.7, ((x - s * 0.39) / 0.075) ** 2 + ((p.v - eye_v) / 0.024) ** 2), (0.05, 0.035, 0.03), 0.3)
        # The upper lid's shadow, and the crease above it.
        lash = np.exp(-(((x - s * 0.40) / 0.19) ** 4) - ((p.v - eye_v - 0.020 + 0.35 * (x - s * 0.40) ** 2) / 0.0065) ** 2)
        p.lay(0.85 * lash, (0.07, 0.045, 0.04), 0.6)
        p.shade(1 - 0.20 * np.exp(-(((x - s * 0.42) / 0.2) ** 4) - ((p.v - eye_v - 0.036) / 0.006) ** 2))
        # Red in the cheeks and grey round the eyes; lines of a hard life.
        p.lay(0.16 * dot(s * 0.70, eye_v - 0.10, 0.28, 0.07), (0.72, 0.36, 0.26))
        p.shade(1 - 0.16 * np.exp(-(((x - s * (0.26 + 0.9 * (eye_v - 0.13 - p.v))) / 0.035) ** 2) - ((p.v - eye_v + 0.185) / 0.05) ** 2))
        brow = smooth(1.0, 0.5, ((x - s * 0.42) / 0.24) ** 2 + ((p.v - eye_v - 0.062 + 0.10 * (np.abs(x) - 0.42) ** 2) / 0.016) ** 2)
        p.lay(brow * 0.9, (0.07, 0.055, 0.05), 0.8)
        p.shade(1 + 0.12 * dot(s * 0.62, eye_v - 0.13, 0.25, 0.07))
        p.shade(1 - 0.22 * dot(s * 0.20, eye_v - 0.17, 0.10, 0.10))
    mouth_v = eye_v - 0.225
    p.lay(0.8 * dot(0, mouth_v, 0.24, 0.018), (0.42, 0.22, 0.18), 0.5)
    p.shade(1 - 0.25 * dot(0, mouth_v - 0.045, 0.22, 0.02))
    # Stubble and moustache; the hair starts at the temples.
    beard = smooth(1.35, 0.9, np.abs(x)) * smooth(eye_v - 0.10, eye_v - 0.18, p.v) * smooth(0.06, 0.16, p.v)
    p.lay(beard * (0.25 + 0.3 * p.noise(60, 90, 81)), (0.16, 0.12, 0.10), 0.8)
    hair = np.maximum(smooth(1.45, 1.6, np.abs(x)) * smooth(0.30, 0.36, p.v), smooth(0.80, 0.84, p.v))
    p.lay(hair, (0.045, 0.04, 0.04), 0.6)
    p.height += 4 * hair * p.noise(4, 120, 82)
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
    p.lay(smooth(0.055, 0.045, p.v), IRON, 0.45, 0.8)
    return p


def flag(w, h):
    p = cloth(w, h, (0.88,) * 3, 1.0, threads=110, seed=90)
    p.height *= 0.35
    p.color = 0.55 * p.color + 0.45 * 0.80
    mon = crest(p, 0.5, 0.62, 0.155, 0.53)
    bar = smooth(0.14, 0.145, p.v) * smooth(0.20, 0.195, p.v)
    p.lay(np.maximum(mon, bar), (0.86, 0.84, 0.77), None, None, 0.0)
    hem = np.maximum(smooth(0.045, 0.035, np.minimum(p.u, 1 - p.u)), smooth(0.02, 0.014, np.minimum(p.v, 1 - p.v)))
    p.shade(1 - 0.25 * hem)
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
    rim = np.maximum(smooth(0.10, 0.08, p.v), smooth(0.90, 0.92, p.v))
    p.lay(rim, (0.60, 0.44, 0.15), 0.35, 0.9)
    return p


def lacing(p, rows, cols, share):
    """Kebiki lacing: rows of plates all but hidden by upright cords."""
    f = (p.v * rows) % 1
    cord = np.abs((p.u * cols) % 1 - 0.5)
    on = smooth(0.46, 0.38, cord) * smooth(1 - share - 0.06, 1 - share, f)
    p.height += 4 * on * (1 - (cord * 2) ** 2) + 5 * f
    p.lay(on, (0.62,) * 3, 0.88, 0.0, 1.0)
    p.shade((0.62 + 0.38 * smooth(0, 0.25, f)) * (0.86 + 0.14 * np.cos(cord * 2 * np.pi) * on))
    # The knots that show between two rows.
    knots = smooth(0.20, 0.12, np.abs(f - 0.12)) * smooth(0.25, 0.15, np.abs((p.u * cols / 6) % 1 - 0.5) * 2)
    p.lay(knots * 0.8, (0.80, 0.76, 0.66), 0.8, 0.0, 0.0)
    return p


def odoshi(w, h):
    return lacing(Patch(w, h, LACQUER, 0.36, 0.1), 1, 26, 0.70)


def laced(w, h):
    """A samurai's cuirass: laced rows under a chest of black leather."""
    p = lacing(Patch(w, h, LACQUER, 0.36, 0.1), 7, 60, 0.62)
    chest = smooth(0.70, 0.71, p.v)
    p.lay(chest, LACQUER, 0.34, 0.05, 0.0)
    p.height = p.height * (1 - chest) + 6 * chest
    edge = smooth(0.012, 0.008, np.abs(p.v - 0.71)) + smooth(0.965, 0.975, p.v)
    p.lay(np.clip(edge, 0, 1), (0.62, 0.46, 0.16), 0.35, 0.9, 0.0)
    p.lay(crest(p, 0.5, 0.83, 0.085, 1.33 * 1.75), (0.66, 0.50, 0.18), 0.35, 0.9, 0.0)
    return p


def menpo(w, h):
    """The face with an iron half mask, u = 0.5 forward as in `face`."""
    p = face(w, h)
    x = face_angle(p.u)
    eye_v = 0.12 + 0.88 * (0.098 + 0.012) / 0.21
    mask = smooth(1.75, 1.65, np.abs(x)) * smooth(eye_v - 0.075, eye_v - 0.09, p.v - 0.05 * np.exp(-((x / 0.22) ** 2)))
    p.lay(mask, (0.24, 0.055, 0.04), 0.30, 0.1)
    wrinkle = np.sin((p.v * 70 + np.abs(x) * 9)) * mask * smooth(0.25, 0.5, np.abs(x))
    p.height += 3 * wrinkle + 5 * mask
    p.shade(1 + 0.25 * wrinkle)
    mouth = np.exp(-((x / 0.42) ** 2 + ((p.v - eye_v + 0.27) / 0.045) ** 2))
    p.lay(smooth(0.45, 0.6, mouth), (0.02, 0.01, 0.01), 0.7)
    teeth = smooth(0.45, 0.6, mouth) * smooth(0.018, 0.012, np.abs(p.v - eye_v + 0.245)) * (np.sin(x * 40) > -0.6)
    p.lay(teeth, (0.72, 0.60, 0.32), 0.4, 0.5)
    hair = smooth(0.030, 0.015, np.abs(p.v - eye_v + 0.205 + 0.05 * np.abs(x))) * smooth(0.75, 0.6, np.abs(x)) * smooth(0.05, 0.10, np.abs(x))
    p.lay(hair, (0.62, 0.58, 0.50), 0.9)
    return p


def samurai_flag(w, h):
    """A pale bar down the middle tells samurai from ashigaru."""
    p = cloth(w, h, (0.88,) * 3, 1.0, threads=110, seed=140)
    p.height *= 0.35
    p.color = 0.55 * p.color + 0.45 * 0.80
    ring = np.hypot((p.u - 0.5) * 0.53, p.v - 0.74)
    pale = np.maximum(smooth(0.105, 0.10, ring) * smooth(0.062, 0.067, ring), smooth(0.07, 0.06, np.abs(p.u - 0.5)) * smooth(0.58, 0.57, p.v))
    p.lay(pale, (0.86, 0.84, 0.77), None, None, 0.0)
    return p


def gold_flag(w, h):
    """The general's: gold, with the crest in the clan's colour."""
    p = cloth(w, h, (0.80, 0.60, 0.16), 0.0, threads=110, seed=150)
    p.height *= 0.35
    p.rough *= 0.6
    p.lay(np.maximum(crest(p, 0.5, 0.60, 0.17, 0.53), smooth(0.92, 0.93, p.v)), (0.86,) * 3, 0.8, 0.0, 1.0)
    return p


def coat(w, h):
    """Brocade in the clan's colour with a gold hem: surcoats and saddle cloths."""
    p = cloth(w, h, (0.72,) * 3, 1.0, seed=160)
    p.height *= 0.5
    flower = smooth(0.30, 0.24, np.hypot((p.u * 6) % 1 - 0.5, (p.v * 6 + 0.5 * (np.floor(p.u * 6) % 2)) % 1 - 0.5))
    p.lay(flower * 0.55, (0.62, 0.47, 0.18), 0.5, 0.5, 0.0)
    edge = np.minimum(np.minimum(p.u, 1 - p.u), np.minimum(p.v, 1 - p.v))
    p.lay(smooth(0.055, 0.045, edge), (0.64, 0.48, 0.17), 0.45, 0.7, 0.0)
    return p


def horse(w, h):
    """Short hair in a neutral tone that the game tints; darker towards v = 0."""
    p = Patch(w, h, (0.66, 0.64, 0.62), 0.55)
    p.shade(0.86 + 0.20 * p.noise(5, 7, 170) + 0.10 * p.noise(90, 40, 171))
    p.height += 1.2 * p.noise(120, 50, 172)
    return p


def horse_hair(w, h):
    p = Patch(w, h, (0.085, 0.07, 0.06), 0.55)
    strands = p.noise(3, 60, 180) * 0.6 + p.noise(5, 110, 181) * 0.4
    p.height += 6 * strands
    p.shade(0.45 + 1.1 * strands)
    return p


PAINT = {
    "kabuto": kabuto,
    "gold": plain((0.74, 0.55, 0.20), 0.30, 0.95, 0.2),
    "leather": plain((0.17, 0.095, 0.06), 0.5, mottle=0.6),
    "odoshi": odoshi,
    "laced": laced,
    "menpo": menpo,
    "samurai_flag": samurai_flag,
    "coat": coat,
    "gold_flag": gold_flag,
    "horse": horse,
    "horse_hair": horse_hair,
    "cuirass": cuirass,
    "face": face,
    "flag": flag,
    "coins": coins,
    "lames": lames,
    "hat": hat,
    "sleeve": sleeve,
    "hemp": hemp,
    "splints": splints,
    "straw": straw,
    "hand": plain(SKIN, 0.65, mottle=0.2),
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


def paint():
    """(color, surface), each (H, W, 4) in 0..1; colour is sRGB."""
    color, surface = np.zeros((H, W, 4)), np.zeros((H, W, 4))
    color[..., :3], surface[...] = 0.2, (0.5, 0.5, 0.8, 0)
    for name, (x, y, w, h) in REGIONS.items():
        p = PAINT[name](w, h)
        dy, dx = np.gradient(p.height)
        # Rows run down the image, the normal's y up it.
        n = np.dstack([-dx, dy, np.full((h, w), 2.2)])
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
