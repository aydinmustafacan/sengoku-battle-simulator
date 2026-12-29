"""Warships of the Sengoku period, at four levels of detail.

Blender's axes: x right (starboard), y towards the bow, z up from the waterline.
Beside its shape a ship knows where men stand on it: `deck` is what the rules
of naval_core read, written to assets/naval/decks.ron.
"""
import math

import numpy as np

from shapes import unit, vec
from ship_paint import LAYERS, METRES

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)
LEVELS = 4
# What the vertex shader does with a vertex: see ship_model.wesl.
RIGID, OAR, SAIL, CLOTH = range(4)


class Hull:
    """A mesh whose vertices know their layer, how they move and when they break."""

    def __init__(self, detail, seed=1):
        self.detail, self.rng = detail, np.random.default_rng(seed)
        self.points, self.normals, self.faces, self.uvs, self.moves, self.breaks = [], [], [], [], [], []
        self.part, self.at, self.gone = RIGID, 0.0, 0.0

    def pick(self, *choices):
        return choices[min(self.detail, len(choices) - 1)]

    def vertex(self, p, n, uv, layer, lever=0.0):
        self.points.append(tuple(p))
        self.normals.append(tuple(unit(n)))
        self.uvs.append(tuple(uv))
        self.moves.append((LAYERS.index(layer) + 32 * self.part, lever))
        self.breaks.append(self.gone)
        return len(self.points) - 1

    def quad(self, a, b, c, d, layer, uv=None, normal=None, levers=(0, 0, 0, 0), both=False):
        """Corners from the bottom left, seen from outside. Without `uv` the
        layer repeats at its natural size, u along a-b."""
        n = np.cross(c - a, d - b)
        if np.linalg.norm(n) < 1e-9:
            return
        n = unit(n) if normal is None else normal
        if uv is None:
            size = METRES[layer]
            u = unit(b - a) if np.linalg.norm(b - a) > 1e-6 else unit(c - d)
            v = np.cross(n, u)
            o = self.rng.random(2)
            uv = [(np.dot(p - a, u) / size + o[0], np.dot(p - a, v) / size + o[1]) for p in (a, b, c, d)]
        for sign in (1, -1) if both else (1,):
            face = [self.vertex(p + n * 0.004 * (sign - 1), n * sign, t, layer, l) for p, t, l in zip((a, b, c, d), uv, levers)]
            self.faces.append(tuple(face if sign > 0 else reversed(face)))

    def box(self, c, x, y, z, layer, bottom=True, top=None):
        """A box around c with half axes x, y, z."""
        p = lambda i, j, k: c + x * i + y * j + z * k
        self.quad(p(-1, -1, -1), p(1, -1, -1), p(1, -1, 1), p(-1, -1, 1), layer)
        self.quad(p(1, 1, -1), p(-1, 1, -1), p(-1, 1, 1), p(1, 1, 1), layer)
        self.quad(p(1, -1, -1), p(1, 1, -1), p(1, 1, 1), p(1, -1, 1), layer)
        self.quad(p(-1, 1, -1), p(-1, -1, -1), p(-1, -1, 1), p(-1, 1, 1), layer)
        self.quad(p(-1, -1, 1), p(1, -1, 1), p(1, 1, 1), p(-1, 1, 1), top or layer)
        if bottom:
            self.quad(p(-1, 1, -1), p(1, 1, -1), p(1, -1, -1), p(-1, -1, -1), layer)

    def rod(self, a, b, ra, rb, layer, n=None, levers=(0.0, 0.0)):
        n = n or self.pick(8, 6, 4, 3)
        d = unit(b - a)
        x = unit(np.cross(d, Z if abs(d[2]) < 0.9 else X))
        y = np.cross(d, x)
        rows = []
        for p, r, v, l in ((a, ra, 0.0, levers[0]), (b, rb, np.linalg.norm(b - a) / METRES.get(layer, 1.0), levers[1])):
            row = []
            for i in range(n + 1):
                t = math.tau * i / n
                out = x * math.cos(t) + y * math.sin(t)
                row.append(self.vertex(p + out * r, out, (v, i / n), layer, l))
            rows.append(row)
        for i in range(n):
            self.faces.append((rows[0][i], rows[0][i + 1], rows[1][i + 1], rows[1][i]))
        self.faces.append(tuple(self.vertex(b + (x * math.cos(math.tau * i / n) + y * math.sin(math.tau * i / n)) * rb, d, (0, 0), layer, levers[1]) for i in range(n)))


class Shape:
    """The lines of a hull: half its width along the waterline, and so on."""

    def __init__(self, length, beam, draught, sheer, blunt, rake):
        self.length, self.beam, self.draught = length, beam, draught
        self.sheer, self.blunt, self.rake = sheer, blunt, rake

    def width(self, t):
        """Share of the beam at t, from the stern (0) to the bow (1)."""
        stern = 0.70 + 0.30 * min(t / 0.30, 1.0) ** 0.7
        start = 0.80 if self.blunt else 0.52
        f = max(t - start, 0) / (1 - start)
        bow = 1 - (0.42 * f**2.2 if self.blunt else 0.97 * f**1.9)
        return min(stern, bow)

    def rows(self, t, gunwale):
        """Points down one side: gunwale, two chines and the bottom plank."""
        w = self.width(t) * self.beam / 2
        lift = self.sheer * (abs(2 * t - 0.9) ** 2.4)
        # The stem leans out over the water.
        y = lambda z: (t - 0.5) * self.length + self.rake * max(t - 0.55, 0) / 0.45 * (z + self.draught) - 0.25 * self.rake * max(0.15 - t, 0) / 0.15 * (z + self.draught)
        rise = self.draught * 0.75 * max(t - 0.72, 0) ** 1.3 * 2.2
        profile = [(1.0, gunwale + lift), (0.93, 0.28 * gunwale), (0.74, -0.45 * self.draught + rise * 0.6), (0.34, -self.draught + rise)]
        return [vec(w * k, y(z), z) for k, z in profile]


def body(m, s, gunwale, layer="hull", wall=None):
    """The planked hull, open above. `wall`: a strip below the gunwale of another layer."""
    n = m.pick(26, 15, 8, 4)
    ts = [k / n for k in range(n + 1)]
    sides = [s.rows(t, gunwale) for t in ts]
    flip = vec(-1, 1, 1)
    along = np.cumsum([0] + [np.linalg.norm(b[1] - a[1]) for a, b in zip(sides, sides[1:])]) / METRES[layer]
    for row in range(3):
        name = wall if wall and row == 0 else layer
        # Smooth along the ship, sharp at the chines, as planks are.
        normals = []
        for k in range(n + 1):
            a, b = sides[max(k - 1, 0)], sides[min(k + 1, n)]
            d = b[row] + b[row + 1] - a[row] - a[row + 1]
            normals.append(unit(np.cross(d, sides[k][row] - sides[k][row + 1])))
        v = [0, 0.55, 1.05, 1.6][row], [0.55, 1.05, 1.6, 2.2][row]
        for side in (1, -1):
            f = vec(1, 1, 1) if side > 0 else flip
            idx = [[m.vertex(sides[k][row + j] * f, normals[k] * f, (along[k], v[j]), name) for j in (0, 1)] for k in range(n + 1)]
            for a, b in zip(idx, idx[1:]):
                face = (a[1], b[1], b[0], a[0])
                m.faces.append(face if side > 0 else tuple(reversed(face)))
    for a, b in zip(sides, sides[1:]):
        m.quad(b[3] * flip, b[3], a[3], a[3] * flip, layer)
    # The transom, and the flat bow of the big ships.
    for ring, turn in ((sides[0], False), (sides[-1], True)):
        for row in range(3):
            c = [ring[row + 1] * flip, ring[row + 1], ring[row], ring[row] * flip]
            m.quad(*([c[1], c[0], c[3], c[2]] if turn else c), wall if wall and row == 0 else layer)
    # The rail, and inside it.
    if m.detail < 3:
        for a, b in zip(sides, sides[1:]):
            for f in (vec(1, 1, 1), flip):
                p, q = a[0] * f, b[0] * f
                out = unit(np.cross(q - p, Z)) * (0.07 if f[0] > 0 else -0.07)
                m.quad(*((p - out, p + out, q + out, q - out) if f[0] > 0 else (p + out, p - out, q - out, q + out)), "beam", normal=Z)
                low = vec(0, 0, 0.75)
                inner = (q - out - low, p - out - low, p - out, q - out)
                m.quad(*(inner if f[0] > 0 else (inner[1], inner[0], inner[3], inner[2])), "boards")
    return sides


def stem(m, s, gunwale, rise, thick):
    """The great timber at the bow of the faster ships."""
    foot, top = s.rows(1.0, gunwale)[2], s.rows(1.0, gunwale)[0]
    foot, top = foot * vec(0, 1, 1), top * vec(0, 1, 1)
    d = unit(top - foot)
    m.box((foot + top + d * rise) / 2, X * thick, np.cross(X, d) * thick * 1.7, (top + d * rise - foot) / 2, "beam")
    if m.detail < 2:
        m.box(top + d * (rise - 0.12), X * thick * 1.25, np.cross(X, d) * thick * 2.0, d * 0.13, "lacquer")


def rudder(m, s, height, size):
    y = -s.length / 2 - 0.35
    m.box(vec(0, y, height * 0.35), X * 0.07, Y * 0.10, Z * (height * 0.65), "beam")
    m.box(vec(0, y - size * 0.45, -s.draught * 0.35), X * 0.05, Y * size * 0.5, Z * s.draught * 0.75, "beam")
    if m.detail < 2:
        m.rod(vec(0, y, height * 0.92), vec(0, y + 2.2, height * 1.05), 0.06, 0.05, "beam")


def oars(m, count, x, y0, y1, z, reach):
    """Sculling oars down each side. The lever is the distance from the pivot."""
    shown = m.pick(count, count, count, 0)
    m.part = OAR
    for k in range(shown):
        y = y0 + (y1 - y0) * (k + 0.5) / shown
        for side in (1, -1):
            pivot = vec(side * x, y, z)
            d = unit(vec(side * reach, -reach * 0.55, -(z + 0.55)))
            long = (z + 0.55) / -d[2]
            tip, neck = pivot + d * long, pivot + d * long * 0.58
            m.rod(pivot - d * 0.5, neck, 0.055, 0.05, "beam", m.pick(6, 4, 3), (-0.5, long * 0.58))
            wide = unit(np.cross(d, Z)) * 0.13
            face = (neck - wide * 0.5, neck + wide * 0.5, tip + wide, tip - wide)
            m.quad(*face, "beam", levers=(long * 0.58, long * 0.58, long, long), both=True)
    m.part = RIGID


def mast(m, y, foot, top, yard, drop, thick=0.17):
    """A mast with one square sail; the lever of the cloth is its height above
    where it lies when furled."""
    m.gone = 0.72
    m.rod(vec(0, y, foot), vec(0, y, top), thick, thick * 0.6, "beam")
    low = top - 0.7 - drop
    n, rows = m.pick(10, 7, 4, 2), m.pick(8, 5, 3, 1)
    m.part = SAIL
    ahead = y + thick + 0.12
    head = drop
    for end in (-1, 1):
        m.rod(vec(0, ahead, low + head), vec(end * yard, ahead, low + head), 0.09, 0.05, "beam", levers=(head, head))
    def cloth(i, j):
        u, v = i / n, j / rows
        belly = 0.16 * drop * math.sin(math.pi * u) ** 0.8 * math.sin(math.pi * min(v * 0.85 + 0.05, 1))
        return vec((2 * u - 1) * yard * 0.96, ahead + 0.1 + belly, low + drop * v)
    for side in (1, -1):
        grid = {}
        for i in range(n + 1):
            for j in range(rows + 1):
                du = cloth(min(i + 1, n), j) - cloth(max(i - 1, 0), j)
                dv = cloth(i, min(j + 1, rows)) - cloth(i, max(j - 1, 0))
                normal = np.cross(dv, du) * side
                grid[i, j] = m.vertex(cloth(i, j) + Y * 0.01 * side, normal, (i / n, 1 - j / rows), "sail", drop * j / rows)
        for i in range(n):
            for j in range(rows):
                f = (grid[i, j], grid[i + 1, j], grid[i + 1, j + 1], grid[i, j + 1])
                m.faces.append(tuple(reversed(f)) if side > 0 else f)
    m.part = RIGID
    if m.detail < 2:
        for end in (-1, 1):
            m.rod(vec(0, y, top - 0.1), vec(end * yard * 0.8, y - yard * 0.9, foot), 0.022, 0.022, "rope", 3)
        m.rod(vec(0, y, top - 0.1), vec(0, y + yard * 1.5, foot), 0.022, 0.022, "rope", 3)
    m.gone = 0.0


def flag(m, at, high, wide, long, gone=0.85):
    """A nobori: a tall banner tied to a pole. The lever is the distance from it."""
    m.gone = gone
    m.rod(at, at + Z * high, 0.045, 0.03, "beam", m.pick(5, 4, 3, 3))
    n, rows = m.pick(5, 3, 2, 1), m.pick(5, 3, 1, 1)
    m.part = CLOTH
    p = lambda i, j: at + vec(0, -0.04 - wide * i / n, high - long + long * j / rows)
    for i in range(n):
        for j in range(rows):
            c = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1))
            uv = [(a / n, 1 - b / rows) for a, b in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
            m.quad(*c, "banner", uv=uv, levers=(wide * i / n, wide * (i + 1) / n, wide * (i + 1) / n, wide * i / n), both=True)
    m.part, m.gone = RIGID, 0.0


def shields(m, line, height, wide, every=1.0):
    """Standing shields along a line of points on the deck. They go one by one."""
    for a, b in zip(line, line[1:]):
        long = np.linalg.norm(b - a)
        count = max(round(long / wide * every), 1) if m.detail < 3 else 1
        for k in range(count):
            p, q = a + (b - a) * (k + 0.03) / count, a + (b - a) * (k + 0.97) / count
            m.gone = float(m.rng.uniform(0.18, 0.95))
            uv = [(0, 1), (1, 1), (1, 0), (0, 0)] if m.detail < 3 else [(0, 1), (long / wide, 1), (long / wide, 0), (0, 0)]
            m.quad(p, q, q + Z * height, p + Z * height, "shield", uv=uv, both=True)
    m.gone = 0.0


def roof(m, c, w, d, high, over=0.7, layer="tiles"):
    """A hipped and tiled roof around c, its ridge along y."""
    e, r = vec(w + over, d + over, 0), max(d - w * 0.55, 0.3)
    p = lambda x, y, z: c + vec(x, y, z)
    corners = [p(e[0], -e[1], 0), p(e[0], e[1], 0), p(-e[0], e[1], 0), p(-e[0], -e[1], 0)]
    ridge = [p(0, -r, high), p(0, r, high)]
    m.quad(corners[0], corners[1], ridge[1], ridge[0], layer)
    m.quad(corners[2], corners[3], ridge[0], ridge[1], layer)
    m.quad(corners[1], corners[2], ridge[1], ridge[1], layer)
    m.quad(corners[3], corners[0], ridge[0], ridge[0], layer)
    m.quad(corners[3], corners[2], corners[1], corners[0], "beam")
    if m.detail < 3:
        m.box(p(0, 0, high + 0.05), X * 0.16, Y * (r + 0.12), Z * 0.13, "tiles")
        if m.detail < 2:
            for k in range(4):
                a, b = corners[k], ridge[1] if k in (1, 2) else ridge[0]
                m.rod(a + Z * 0.04, b + Z * 0.04, 0.09, 0.09, "tiles", 4)
            for end in (-1, 1):
                m.box(p(0, end * (r + 0.05), high + 0.35), X * 0.10, Y * 0.13, Z * 0.26, "lacquer")


def storey(m, c, w, d, high, layer, windows=True):
    """Four walls with barred windows."""
    ring = [vec(w, -d, 0), vec(w, d, 0), vec(-w, d, 0), vec(-w, -d, 0)]
    for a, b in zip(ring, ring[1:] + ring[:1]):
        a, b = c + a, c + b
        m.quad(a, b, b + Z * high, a + Z * high, layer)
        if windows and m.detail < 3:
            out, long = unit(np.cross(b - a, Z)), np.linalg.norm(b - a)
            for k in range(max(int(long / 1.6), 1)):
                mid = a + (b - a) * (k + 0.5) / max(int(long / 1.6), 1) + Z * high * 0.56 + out * 0.02
                half = unit(b - a) * 0.36
                m.quad(mid - half - Z * 0.3, mid + half - Z * 0.3, mid + half + Z * 0.3, mid - half + Z * 0.3, "beam", uv=[(0, 0)] * 4)
                if m.detail == 0:
                    for bar in (-0.6, 0, 0.6):
                        m.box(mid + half * bar + out * 0.03, unit(b - a) * 0.035, out * 0.03, Z * 0.3, "boards", bottom=False)
    if m.detail < 2:
        for p in ring:
            m.box(c + p + Z * high / 2, X * 0.10, Y * 0.10, Z * high / 2, "beam", bottom=False)


def gallery(m, w, y0, y1, z0, z1, layer, slits, cut=0.0):
    """The box over the hull that hides the rowers and carries the fighting deck,
    with loopholes along it. `cut`: how far its bow corners are taken off."""
    ring = [vec(w * 0.92, y0, 0), vec(w, y0 + 1.5, 0), vec(w, y1 - max(cut, 0.6), 0), vec(w - max(cut * 0.6, 0.3), y1, 0)]
    ring += [p * vec(-1, 1, 1) for p in reversed(ring)]
    for k, (a, b) in enumerate(zip(ring, ring[1:] + ring[:1])):
        lo, hi = Z * z0, Z * z1
        long = np.linalg.norm(b - a)
        parts = max(round(long / 4.8), 1) if m.detail < 3 else 1
        for i in range(parts):
            p, q = a + (b - a) * i / parts, a + (b - a) * (i + 1) / parts
            size = np.linalg.norm(q - p) / METRES[layer]
            m.quad(p + lo, q + lo, q + hi, p + hi, layer, uv=[(0, 1), (size, 1), (size, 0), (0, 0)] if layer == "boards" else None)
        if m.detail < 2 and slits:
            out = unit(np.cross(b - a, Z))
            for i in range(int(long / 1.2)):
                c = a + (b - a) * (i + 0.5) / int(long / 1.2) + Z * (z0 + (z1 - z0) * 0.62) + out * 0.015
                half = unit(b - a) * (0.09 if i % 2 else 0.16)
                m.quad(c - half - Z * 0.17, c + half - Z * 0.17, c + half + Z * 0.17, c - half + Z * 0.17, "beam", uv=[(0, 0)] * 4)
    # The deck on top, jutting out a little.
    top = [p * vec(1.03, 1.004, 1) for p in ring]
    left, right = top[4:][::-1], top[:4]
    for (a, b), (c, d) in zip(zip(right, right[1:]), zip(left, left[1:])):
        m.quad(c + Z * z1, a + Z * z1, b + Z * z1, d + Z * z1, "deck", normal=Z)
        if m.detail < 3:
            m.quad(d + Z * (z1 - 0.16), b + Z * (z1 - 0.16), a + Z * (z1 - 0.16), c + Z * (z1 - 0.16), "beam")
    if m.detail < 3:
        for a, b in zip(top, top[1:] + top[:1]):
            m.quad(a + Z * (z1 - 0.16), b + Z * (z1 - 0.16), b + Z * z1, a + Z * z1, "beam")
    return [p + Z * z1 for p in top]


def floor(m, s, gunwale, z, t0, t1):
    """Planks inside an open hull."""
    n = m.pick(12, 8, 5, 3)
    for k in range(n):
        a, b = (s.rows(t0 + (t1 - t0) * (k + i) / n, gunwale) for i in (0, 1))
        at = lambda ring, side: vec(side * ring[0][0] * 0.96, ring[0][1] - s.rake * 0.3 * max(ring[0][1], 0) / s.length, z)
        m.quad(at(a, -1), at(a, 1), at(b, 1), at(b, -1), "deck", normal=Z)


def curtain(m, w, y0, y1, z, high):
    """A camp curtain in the clan's colour, hung around the commander."""
    if m.detail > 2:
        return
    m.part, m.gone = CLOTH, 0.6
    for side in (1, -1):
        a, b = vec(side * w, y0, z), vec(side * w, y1, z)
        n = max(round((y1 - y0) / 1.6), 1)
        for k in range(n):
            p, q = a + (b - a) * k / n, a + (b - a) * (k + 1) / n
            # As much of the banner as leaves its crest round.
            uv = [(-0.1, 0.353), (1.1, 0.353), (1.1, 0.147), (-0.1, 0.147)]
            m.quad(p, q, q + Z * high, p + Z * high, "banner", uv=uv, levers=(0.25, 0.25, 0, 0), both=True)
    m.part, m.gone = RIGID, 0.0


def gun(m, c, out):
    """An ozutsu, a heavy matchlock on a wooden bed."""
    if m.detail > 2:
        return
    side = np.cross(out, Z)
    m.box(c - out * 0.2 + Z * 0.22, side * 0.20, out * 0.75, Z * 0.14, "beam")
    m.rod(c - out * 0.6 + Z * 0.46, c + out * 1.25 + Z * 0.50, 0.15, 0.12, "iron")


def rail_stations(z, half, y0, y1, step, inset=0.55):
    """Places along both sides, from amidships outwards: (x, y, z, side)."""
    n = int((y1 - y0) / step)
    ys = sorted((y0 + (y1 - y0) * (k + 0.5) / n for k in range(n)), key=abs)
    return [(side * (half - inset), y, z, side) for y in ys for side in (1, -1)]


def kobaya(detail):
    """A small, fast boat, open but for a low board along each side."""
    m, s = Hull(detail, 2), Shape(14.0, 2.9, 0.55, 0.42, False, 0.55)
    body(m, s, 0.95)
    floor(m, s, 0.95, 0.42, 0.0, 1.0)
    stem(m, s, 0.95, 0.75, 0.10)
    rudder(m, s, 1.5, 0.8)
    if detail < 3:
        for t in (0.16, 0.30, 0.44, 0.58, 0.72):
            a = s.rows(t, 0.95)[0]
            m.box(vec(0, a[1], 0.86), X * a[0] * 0.98, Y * 0.12, Z * 0.05, "beam")
    line = [s.rows(t, 0.95)[0] for t in (0.12, 0.30, 0.50, 0.70, 0.80)]
    shields(m, line, 0.55, 1.0)
    shields(m, [p * vec(-1, 1, 1) for p in reversed(line)], 0.55, 1.0)
    oars(m, 6, 1.36, -5.2, 3.0, 1.0, 1.6)
    mast(m, 1.0, 0.4, 7.2, 2.3, 4.6, 0.10)
    flag(m, vec(0, -5.9, 0.9), 3.6, 0.65, 2.6)
    places = rail_stations(0.42, 1.36, -4.6, 3.6, 1.15, 0.50) + [(0.0, y, 0.42, 0) for y in (4.4, -5.0, 2.2, -1.0)]
    return m, dict(length=14.0, beam=2.9, draught=0.55, deck=0.42, bulwark=1.5, half=1.0, bow=4.9, stern=-5.6, oars=12, blocks=[], stations=places, guns=[])


def sekibune(detail):
    """The workhorse: long and lean, with a raked stem and a boarded gallery."""
    m, s = Hull(detail, 3), Shape(25.0, 5.4, 1.1, 0.85, False, 0.62)
    body(m, s, 1.35)
    stem(m, s, 1.35, 1.1, 0.16)
    rudder(m, s, 2.8, 1.4)
    floor(m, s, 1.35, 1.15, 0.0, 1.0)
    top = gallery(m, 2.85, -10.6, 7.6, 1.35, 2.85, "boards", True, 1.4)
    shields(m, top + top[:1], 0.95, 0.9)
    storey(m, vec(0, -5.6, 2.85), 1.45, 2.2, 1.95, "boards")
    roof(m, vec(0, -5.6, 4.80), 1.45, 2.2, 1.0, 0.5)
    oars(m, 16, 2.82, -9.8, 6.4, 1.55, 2.3)
    mast(m, 1.4, 2.7, 13.0, 3.9, 7.4)
    for y in (-10.2, -8.9):
        for side in (1, -1):
            flag(m, vec(side * 2.2, y, 2.85), 4.4, 0.75, 3.2)
    curtain(m, 1.52, -7.8, -3.4, 3.2, 1.1)
    places = rail_stations(2.85, 2.85, -9.6, 6.2, 1.1)
    places += [(x, y, 2.85, 0) for y in (4.6, 3.4, 5.8, 0.2, -1.0, -2.2, -8.8) for x in (0.8, -0.8)]
    return m, dict(length=25.0, beam=5.7, draught=1.1, deck=2.85, bulwark=3.8, half=2.6, bow=7.0, stern=-10.2, oars=32, blocks=[(-1.7, -8.0, 1.7, -3.2)], stations=places, guns=[(0.0, 6.6, 2.85)])


def castle_ship(detail, iron):
    """Atakebune, a floating castle; and Oda's, which was clad in iron plates."""
    m, s = Hull(detail, 5 if iron else 4), Shape(38.0 if iron else 34.0, 11.6 if iron else 10.4, 1.9 if iron else 1.7, 0.5, True, 0.30)
    skin, wall = ("iron", "iron") if iron else ("hull", "boards")
    half, end, deck = s.beam / 2 + 0.25, s.length / 2, 5.0
    body(m, s, 1.7, "hull", "iron" if iron else None)
    rudder(m, s, 3.6, 2.2)
    floor(m, s, 1.7, 1.55, 0.0, 1.0)
    top = gallery(m, half, -end + 0.4, end - 0.9, 1.7, deck, skin if iron else wall, True, 2.4)
    if detail < 3:
        # A heavy beam between the two rows of loopholes.
        for side in (1, -1):
            m.box(vec(side * (half + 0.05), 0, 3.25), X * 0.10, Y * (end - 3.4), Z * 0.12, "beam")
    shields(m, top + top[:1], 1.15, 1.05)
    # The keep.
    y = -4.5
    storey(m, vec(0, y, deck), 2.9, 5.0, 2.6, wall)
    roof(m, vec(0, y, deck + 2.6), 2.9, 5.0, 0.95, 0.75)
    storey(m, vec(0, y, deck + 3.1), 2.0, 3.0, 2.3, "plaster")
    roof(m, vec(0, y, deck + 5.4), 2.0, 3.0, 1.25, 0.7)
    curtain(m, 2.97, y - 5.0, y + 5.0, deck + 0.9, 1.2)
    oars(m, 26 if iron else 22, half - 0.02, -end + 2.2, end - 4.0, 1.95, 2.9)
    mast(m, 6.2, deck, deck + 13.5, 5.6, 9.6, 0.26)
    for k in range(3):
        for side in (1, -1):
            flag(m, vec(side * (half - 0.7), -end + 1.6 + 1.7 * k, deck), 5.4, 0.9, 4.0)
    guns = [(x, end - 2.6, deck) for x in ((-2.4, 0.0, 2.4) if iron else (0.0,))]
    for g in guns:
        gun(m, vec(*g), Y)
    if iron:
        for gy in (3.4, 9.2):
            for side in (1, -1):
                guns.append((side * (half - 1.3), gy, deck))
                gun(m, vec(*guns[-1]), X * side)
    places = rail_stations(deck, half, -end + 2.4, end - 4.2, 1.1)
    places += [(x, gy, deck, 0) for gy in (3.2, 4.4, 8.0, 9.2, 10.4, 11.6, 2.0) for x in (1.0, -1.0, 3.0, -3.0)]
    places += [(x, gy, deck, 0) for gy in (-11.4, -12.6) for x in (1.0, -1.0, 2.8, -2.8)]
    return m, dict(length=s.length, beam=2 * half, draught=s.draught, deck=deck, bulwark=deck + 1.15, half=half - 0.25, bow=end - 1.7, stern=-end + 1.0,
                   oars=52 if iron else 44, blocks=[(-3.15, y - 5.25, 3.15, y + 5.25)], stations=places, guns=guns)


def wreck(detail):
    """What floats where a ship went down."""
    m = Hull(detail, 9)
    for k in range(m.pick(16, 10, 6, 3)):
        a, r, t = m.rng.uniform(0, math.tau), 5.5 * math.sqrt(m.rng.random()), m.rng.uniform(0, math.tau)
        x = vec(math.cos(t), math.sin(t), m.rng.uniform(-0.12, 0.12))
        m.box(vec(math.cos(a) * r, math.sin(a) * r, 0.02), unit(x) * m.rng.uniform(0.6, 2.4), vec(-math.sin(t), math.cos(t), 0) * m.rng.uniform(0.07, 0.35), Z * 0.06, ("hull", "beam", "deck")[k % 3])
    return m, None


def standard(detail):
    """What the flagship carries at her stern: a great fan with the clan's disc
    over a long banner. Its foot is at the origin."""
    m = Hull(detail, 11)
    flag(m, vec(0, 0, 0), 7.6, 1.25, 4.6)
    m.gone = 0.85
    hub, reach, n = 7.3, 1.7, m.pick(14, 10, 6, 4)
    rib = lambda k, r: vec(math.sin(a := math.radians(150) * (k / n - 0.5)) * r, 0.05 * (-1) ** k, hub + math.cos(a) * r)
    for k in range(n):
        m.quad(rib(k, 0.22), rib(k + 1, 0.22), rib(k + 1, reach), rib(k, reach), "plaster", both=True)
    # The disc stands out on either side of it.
    rows, r = m.pick(8, 6, 4, 2), 0.52
    edge = lambda k: (math.cos(a := math.pi * k / rows) * r, math.sin(a) * r)
    for side in (1, -1):
        for k in range(rows):
            (z0, x0), (z1, x1) = edge(k + 1), edge(k)
            p = lambda x, z: vec(x * side, -0.09 * side, hub + 1.05 + z)
            m.quad(p(-x0, z0), p(x0, z0), p(x1, z1), p(-x1, z1), "banner", uv=[(0.5, 0.52)] * 4, normal=-Y * side)
    return m, None


SHIPS = {"standard": standard, "kobaya": kobaya, "sekibune": sekibune, "atakebune": lambda d: castle_ship(d, False), "tekkosen": lambda d: castle_ship(d, True), "wreck": wreck}
