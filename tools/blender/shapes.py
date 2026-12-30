"""Building blocks for models: every vertex knows its two bones and its place
in the texture atlas. Blender's axes: x right, y forward, z up."""
import math

import numpy as np

from atlas import H, REGIONS, W


# Texels between a sculpt's layout and the edge of its region.
EDGE = 2


def vec(*v):
    return np.array(v, float)


def unit(v):
    return v / max(np.linalg.norm(v), 1e-9)


class Shape:
    def __init__(self, level):
        """`level`: 0 has everything. `detail` says which parts and how round,
        for four of the levels; level 2 is level 1 made of fewer pieces."""
        self.level, self.detail = level, (0, 1, 1, 2, 3)[level]
        self.points, self.faces, self.uvs, self.skins, self.regions = [], [], [], [], []
        self.region = None
        # Regions of the atlas to use for others: the same garment in other cloth.
        self.instead = {}
        # Of sculpted parts, which know better than their triangles.
        self.normals = {}
        # Headgear that only some men wear: 0 for what everyone has. See PARTS in soldiers.py.
        self.part, self.parts = 0, []
        # How freely wind and stride move a place, 0 to 1: a function while
        # something that hangs is being made.
        self.hang, self.loose = None, []

    def pick(self, *choices):
        """One value per level of detail."""
        c = choices[min(self.detail, len(choices) - 1)]
        return max(round(c * 0.62), 5) if self.level == 2 and type(c) is int and c > 7 else c

    def uv(self, region, u, v, exact=False):
        region = self.instead.get(region, region)
        self.region = region
        x, y, w, h = REGIONS[region]
        if exact:
            # A layout of its own that fills the region.
            return (x + EDGE + u * (w - 2 * EDGE)) / W, 1 - (y + EDGE + (1 - v) * (h - 2 * EDGE)) / H
        pad = 6
        # Far off, neighbours in the atlas bleed into each other. The simple
        # models stay near the middle of their region.
        if region.endswith("flag") and self.detail >= 2:
            # Which side a man is on matters more there than the white crest.
            if self.detail == 3:
                u, v = 0.3 + 0.4 * u, 0.26 + 0.06 * v
        elif self.detail >= 2:
            u, v = 0.5 + (u - 0.5) * 0.4, 0.5 + (v - 0.5) * 0.6
        u, v = min(max(u, 0), 1), min(max(v, 0), 1)
        return (x + pad + u * (w - 2 * pad)) / W, 1 - (y + pad + (1 - v) * (h - 2 * pad)) / H

    def vertex(self, p, uv, skin):
        self.points.append(tuple(p))
        self.uvs.append(uv)
        self.skins.append(skin)
        self.regions.append(self.region)
        self.parts.append(self.part)
        self.loose.append(float(min(max(self.hang(p), 0.0), 1.0)) if self.hang else 0.0)
        return len(self.points) - 1

    def join(self, other):
        """Adds everything in another model."""
        n = len(self.points)
        self.points += other.points
        self.uvs += other.uvs
        self.skins += other.skins
        self.regions += other.regions
        self.parts += other.parts
        self.loose += other.loose
        self.faces += [tuple(i + n for i in f) for f in other.faces]
        self.normals.update({i + n: v for i, v in other.normals.items()})

    def loft(self, rings, region, n, skin=None, caps=(False, False), turn=0.0, u0=0.0, u1=1.0):
        """Skin over a row of ellipses. A ring: (centre, x axis, y axis, v) and
        optionally its own skin. The axes carry the radii; x × y points along
        the row."""
        rows = []
        for ring in rings:
            c, ax, ay, v = ring[:4]
            s = ring[4] if len(ring) > 4 else skin
            row = []
            for i in range(n + 1):
                a = (i / n) * math.tau + turn
                row.append(self.vertex(c + ax * math.cos(a) + ay * math.sin(a), self.uv(region, u0 + (u1 - u0) * i / n, v), s))
            rows.append(row)
        for a, b in zip(rows, rows[1:]):
            for i in range(n):
                self.faces.append((a[i], a[i + 1], b[i + 1], b[i]))
        for want, row, flip in ((caps[0], rows[0], True), (caps[1], rows[-1], False)):
            if want:
                f = row[:-1]
                self.faces.append(tuple(reversed(f)) if flip else tuple(f))

    def tube(self, a, b, ra, rb, region, n, skin, caps=(True, True), flat=1.0, side=None):
        """A straight rod from a to b; `flat` squashes it along one axis."""
        d = unit(b - a)
        x = side if side is not None else vec(1, 0, 0) if abs(d[0]) < 0.9 else vec(0, 1, 0)
        x = unit(x - d * np.dot(x, d))
        y = np.cross(d, x)
        self.loft([(a, x * ra, y * ra * flat, 0.0), (b, x * rb, y * rb * flat, 1.0)], region, n, skin, caps)

    def box(self, c, x, y, z, region, skin, taper=1.0, uv=(0, 0, 1, 1)):
        """A box with half axes x, y, z; `taper` scales its lower end. The faces
        towards ±y show the whole region, the others its edge."""
        def p(i, j, k):
            t = taper if k < 0 else 1.0
            return c + x * i * t + y * j * t + z * k

        u0, v0, u1, v1 = uv
        for n, corners in {
            "front": [(1, 1, -1), (-1, 1, -1), (-1, 1, 1), (1, 1, 1)],
            "back": [(-1, -1, -1), (1, -1, -1), (1, -1, 1), (-1, -1, 1)],
            "right": [(1, -1, -1), (1, 1, -1), (1, 1, 1), (1, -1, 1)],
            "left": [(-1, 1, -1), (-1, -1, -1), (-1, -1, 1), (-1, 1, 1)],
            "top": [(-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)],
            "bottom": [(-1, 1, -1), (1, 1, -1), (1, -1, -1), (-1, -1, -1)],
        }.items():
            if n in ("top", "bottom"):
                at = v1 if n == "top" else v0
                uvs = [(u0, at), (u1, at), (u1, at), (u0, at)]
            elif n in ("left", "right"):
                at = u0 if n == "left" else u1
                uvs = [(at, v0), (at, v0), (at, v1), (at, v1)]
            else:
                uvs = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
            self.faces.append(tuple(self.vertex(p(*q), self.uv(region, *t), skin) for q, t in zip(corners, uvs)))

    def sheet(self, grid, region, skin, thickness=0.004):
        """A two-sided cloth from a grid of points, rows from the top."""
        g = np.array(grid, float)
        rows, cols = g.shape[:2]
        for side in (1, -1):
            idx = np.zeros((rows, cols), int)
            for r in range(rows):
                for c in range(cols):
                    du = g[r, min(c + 1, cols - 1)] - g[r, max(c - 1, 0)]
                    dv = g[max(r - 1, 0), c] - g[min(r + 1, rows - 1), c]
                    n = unit(np.cross(du, dv))
                    idx[r, c] = self.vertex(g[r, c] + n * thickness / 2 * side, self.uv(region, c / (cols - 1), 1 - r / (rows - 1)), skin)
            for r in range(rows - 1):
                for c in range(cols - 1):
                    f = (idx[r + 1, c], idx[r + 1, c + 1], idx[r, c + 1], idx[r, c])
                    self.faces.append(f if side > 0 else tuple(reversed(f)))
