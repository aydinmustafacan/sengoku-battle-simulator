"""Sculpts in code: bodies as blends of simple solids, turned into meshes.

A solid is a function from points (N, 3) to distances, negative inside. `Clay`
blends them softly into one another, as muscles lie under skin. Bodies are the
same on both sides: only x >= 0 is sculpted, and both halves share a texture.
"""
import bmesh
import bpy
import numpy as np

from atlas import REGIONS
from shapes import EDGE, unit, vec


def cone(a, b, ra, rb, side=None):
    """A limb from a to b with rounded ends. Radii: (sideways, other way)."""
    a, b = np.asarray(a, np.float32), np.asarray(b, np.float32)
    ra, rb = (np.broadcast_to(np.asarray(r, np.float32), 2) for r in (ra, rb))
    d = unit(b - a)
    x = np.asarray(side if side is not None else (1, 0, 0), float)
    x = unit(x - d * np.dot(x, d)).astype(np.float32)
    y = np.cross(d, x).astype(np.float32)
    long = float(np.linalg.norm(b - a))
    d = d.astype(np.float32)

    def f(p):
        q = p - a
        t = q @ d
        k = np.clip(t / long, 0, 1)
        over = t - k * long
        rx, ry = ra[0] + (rb[0] - ra[0]) * k, ra[1] + (rb[1] - ra[1]) * k
        r = np.minimum(rx, ry)
        u, v = q @ x, q @ y
        s = np.sqrt((u / rx) ** 2 + (v / ry) ** 2 + (over / r) ** 2)
        g = np.sqrt((u / rx**2) ** 2 + (v / ry**2) ** 2 + (over / r**2) ** 2)
        return s * (s - 1) / np.maximum(g, 1e-6)

    return f


def ball(c, r, x=None, y=None):
    """An ellipsoid with radii r along its own axes; x and y are the first two."""
    c, r = np.asarray(c, np.float32), np.broadcast_to(np.asarray(r, np.float32), 3)
    x = unit(np.asarray(x if x is not None else (1, 0, 0), float))
    y = np.asarray(y if y is not None else (0, 1, 0), float)
    y = unit(y - x * np.dot(x, y))
    axes = np.stack([x, y, np.cross(x, y)]).astype(np.float32)

    def f(p):
        q = (p - c) @ axes.T
        s = np.sqrt(((q / r) ** 2).sum(-1))
        g = np.sqrt(((q / r**2) ** 2).sum(-1))
        return s * (s - 1) / np.maximum(g, 1e-6)

    return f


class Clay:
    def __init__(self):
        self.steps = []

    def add(self, solid, soft=0.02):
        self.steps.append((1, solid, soft))
        return self

    def cut(self, solid, soft=0.01):
        self.steps.append((-1, solid, soft))
        return self

    def warp(self, f):
        """Adds f(points) to the distance, as for folds."""
        self.steps.append((0, f, 0))
        return self

    def __call__(self, p):
        p = np.asarray(p, np.float32)
        d = np.full(len(p), 1e3, np.float32)
        for kind, solid, k in self.steps:
            e = solid(p)
            if kind == 0:
                d = d + e
            elif kind > 0:
                h = np.maximum(k - np.abs(d - e), 0) / max(k, 1e-6)
                d = np.minimum(d, e) - h * h * k / 4
            else:
                h = np.maximum(k - np.abs(d + e), 0) / max(k, 1e-6)
                d = np.maximum(d, -e) + h * h * k / 4
        return d

    def slope(self, p, e=0.001):
        p = np.asarray(p, np.float32)
        g = np.stack([self(p + o) - self(p - o) for o in np.eye(3, dtype=np.float32) * e], -1)
        return g / np.maximum(np.linalg.norm(g, axis=-1, keepdims=True), 1e-9)


def surface(clay, low, high, h, half=True):
    """Triangles of the surface within a box: (points, quads). With `half`,
    only x >= 0, closed exactly at x = 0."""
    low, high = np.array(low, float), np.array(high, float)
    if half:
        low[0] = -h / 2
    n = np.ceil((high - low) / h).astype(int) + 1
    step = 8
    n = (np.ceil((n - 1) / step) * step + 1).astype(int)
    d = np.empty(n, np.float32)
    # Far from the surface, one sample stands for a whole block.
    blocks = [np.arange(0, k - 1, step) for k in n]
    grid = np.stack(np.meshgrid(*blocks, indexing="ij"), -1).reshape(-1, 3)
    mid = clay(low + (grid + step / 2) * h)
    near = np.abs(mid) < step * h * 1.6
    for g, v in zip(grid[~near], mid[~near]):
        d[g[0] : g[0] + step + 1, g[1] : g[1] + step + 1, g[2] : g[2] + step + 1] = v
    cells = np.stack(np.meshgrid(*[np.arange(step + 1)] * 3, indexing="ij"), -1).reshape(-1, 3)
    near = grid[near]
    for i in range(0, len(near), 400):
        at = near[i : i + 400, None] + cells[None]
        at = at.reshape(-1, 3)
        d[at[:, 0], at[:, 1], at[:, 2]] = clay(low + at * h)
    inside = d < 0
    c = [inside[i : n[0] - 1 + i, j : n[1] - 1 + j, k : n[2] - 1 + k] for i in (0, 1) for j in (0, 1) for k in (0, 1)]
    count = sum(x.astype(np.int8) for x in c)
    cell = np.argwhere((count > 0) & (count < 8))
    index = np.full(n - 1, -1, int)
    index[tuple(cell.T)] = np.arange(len(cell))
    total, hits = np.zeros((len(cell), 3)), np.zeros(len(cell))
    corner = lambda o: d[cell[:, 0] + o[0], cell[:, 1] + o[1], cell[:, 2] + o[2]]
    for axis in range(3):
        for u in (0, 1):
            for v in (0, 1):
                a = np.insert([u, v], axis, 0)
                b = np.insert([u, v], axis, 1)
                da, db = corner(a), corner(b)
                cross = (da < 0) != (db < 0)
                t = np.where(cross, da / np.where(cross, da - db, 1), 0)
                total[cross] += (a + (b - a) * t[:, None])[cross]
                hits += cross
    points = low + (cell + total / hits[:, None]) * h
    # Pull them onto the surface proper.
    for _ in range(2):
        points -= clay.slope(points, h / 2) * np.clip(clay(points), -h / 2, h / 2)[:, None]
    quads = []
    for axis in range(3):
        o = [k for k in range(3) if k != axis]
        a = np.moveaxis(inside, axis, 0)
        change = np.moveaxis(a[:-1] != a[1:], 0, axis)
        at = np.argwhere(change)
        ok = (at[:, o[0]] > 0) & (at[:, o[1]] > 0) & (at[:, o[0]] < n[o[0]] - 1) & (at[:, o[1]] < n[o[1]] - 1)
        at = at[ok]
        e0, e1 = np.eye(3, dtype=int)[o[0]], np.eye(3, dtype=int)[o[1]]
        q = np.stack([index[tuple((at - x).T)] for x in (e0 + e1, e1, 0 * e0, e0)], -1)
        flip = inside[tuple(at.T)] == (axis == 1)
        q[flip] = q[flip][:, ::-1]
        quads.append(q)
    quads = np.concatenate(quads)
    quads = quads[(quads >= 0).all(1)]
    if half:
        points[cell[:, 0] == 0, 0] = 0
    return points, quads


def reduce(points, faces, triangles, half=True, uv=None, fine=None):
    """Fewer triangles where the surface is flat. The seam at x = 0 stays.
    `fine` maps points to a share below 1: the higher, the more stay there."""
    mesh = bpy.data.meshes.new("clay")
    mesh.from_pydata(np.asarray(points).tolist(), [], np.asarray(faces).tolist() if not isinstance(faces, list) else faces)
    mesh.update()
    if uv is not None:
        layer = mesh.uv_layers.new(name="UVMap")
        layer.data.foreach_set("uv", np.asarray(uv, np.float32).ravel())
    obj = bpy.data.objects.new("clay", mesh)
    bpy.context.collection.objects.link(obj)
    now = sum(len(p.vertices) - 2 for p in mesh.polygons)
    mod = obj.modifiers.new("fewer", "DECIMATE")
    mod.ratio = min(1, triangles / now)
    mod.use_collapse_triangulate = True
    if fine is not None:
        group = obj.vertex_groups.new(name="fine")
        for i, w in enumerate(fine(np.asarray(points))):
            # The more weight, the sooner it goes; at 0 it never would.
            group.add([i], 1 - float(w), "REPLACE")
        mod.vertex_group, mod.vertex_group_factor = "fine", 1
    done = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    p = np.empty(len(done.vertices) * 3)
    done.vertices.foreach_get("co", p)
    p = p.reshape(-1, 3)
    f = np.array([t.vertices for t in done.polygons])
    t = None
    if uv is not None:
        t = np.empty(len(done.loops) * 2)
        done.uv_layers[0].data.foreach_get("uv", t)
        t = t.reshape(-1, 3, 2)
    if half:
        p[np.abs(p[:, 0]) < 1e-3, 0] = 0
    obj.to_mesh_clear()
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(mesh)
    return p, f, t


def unwrap(points, faces, angle=66, margin=0.012):
    """Lays the triangles out flat: uv per corner, (faces, 3, 2), in 0..1."""
    mesh = bpy.data.meshes.new("flat")
    mesh.from_pydata(np.asarray(points).tolist(), [], np.asarray(faces).tolist())
    mesh.uv_layers.new(name="UVMap")
    obj = bpy.data.objects.new("flat", mesh)
    bpy.context.collection.objects.link(obj)
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=np.radians(angle), island_margin=margin, area_weight=0.6, correct_aspect=False, scale_to_bounds=True)
    bpy.ops.object.mode_set(mode="OBJECT")
    uv = np.empty(len(mesh.loops) * 2)
    mesh.uv_layers[0].data.foreach_get("uv", uv)
    bpy.data.objects.remove(obj)
    bpy.data.meshes.remove(mesh)
    return uv.reshape(-1, 3, 2)


def texels(points, faces, uv, w, h):
    """Where on the body each texel lies: (positions (h, w, 3), which chart
    (h, w), -1 for none). Texel rows run down, v up."""
    at, chart = np.zeros((h, w, 3)), np.full((h, w), -1)
    # Triangles that share an edge in the layout belong together.
    key = {}
    parent = list(range(len(faces)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, t in enumerate(np.round(uv * 8192).astype(int)):
        for a, b in ((0, 1), (1, 2), (2, 0)):
            e = tuple(sorted((tuple(t[a]), tuple(t[b]))))
            if e in key:
                parent[root(i)] = root(key[e])
            key[e] = i
    size = np.array([w, h])
    for i, (f, t) in enumerate(zip(faces, uv)):
        q = np.column_stack([t[:, 0], 1 - t[:, 1]]) * size - 0.5
        lo = np.maximum(np.floor(q.min(0)).astype(int), 0)
        hi = np.minimum(np.ceil(q.max(0)).astype(int), size - 1)
        if (hi < lo).any():
            continue
        x, y = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1))
        m = np.array([q[1] - q[0], q[2] - q[0]]).T
        det = np.linalg.det(m)
        if abs(det) < 1e-9:
            continue
        s = np.linalg.inv(m) @ np.stack([x.ravel() - q[0, 0], y.ravel() - q[0, 1]])
        ok = (s[0] >= -0.02) & (s[1] >= -0.02) & (s.sum(0) <= 1.02)
        p = points[f]
        at[y.ravel()[ok], x.ravel()[ok]] = p[0] + s[0][ok, None] * (p[1] - p[0]) + s[1][ok, None] * (p[2] - p[0])
        chart[y.ravel()[ok], x.ravel()[ok]] = root(i)
    return at, chart


def spread(images, known, steps=12):
    """Fills the gaps between charts from their edges, for the smaller mips."""
    known = known.copy()
    for _ in range(steps):
        total, count = [np.zeros_like(i) for i in images], np.zeros(known.shape)
        for axis, by in ((0, 1), (0, -1), (1, 1), (1, -1)):
            k = np.roll(known, by, axis)
            count += k
            for t, i in zip(total, images):
                t += np.roll(i, by, axis) * (k if i.ndim == 2 else k[..., None])
        new = ~known & (count > 0)
        for t, i in zip(total, images):
            i[new] = t[new] / (count[new] if i.ndim == 2 else count[new][:, None])
        known |= new
    return images


class Sculpt:
    """A sculpted body at several levels of detail with one layout for its texture."""

    def __init__(self, clay, low, high, h, triangles, half=True, angle=66, keep=None):
        self.clay, self.half = clay, half
        fine = surface(clay, low, high, h, half)
        self.levels = []
        p, f, _ = reduce(*fine, triangles[0] // (2 if half else 1), half, fine=keep)
        uv = unwrap(p, f, angle)
        self.levels.append((p, f, uv))
        for k, n in enumerate(triangles[1:]):
            # From afar only the outline counts.
            self.levels.append(reduce(p, f, n // (2 if half else 1), half, uv, keep if k == 0 else None))

    def paint(self, region, w, h):
        """Texel positions and charts, on the finest model, for a region that is
        painted with w x h texels."""
        p, f, uv = self.levels[0]
        edge = np.array([EDGE / REGIONS[region][2], EDGE / REGIONS[region][3]])
        return texels(p, f, edge + uv * (1 - 2 * edge), w, h)

    def blob(self, m, region, near, rings, n):
        """Far off: a plain shape with the colour that the sculpt has at `near`."""
        p, f, uv = self.levels[1]
        middle = p[f].mean(axis=1)
        u, v = uv[int(np.argmin(((middle - near) ** 2).sum(-1)))].mean(axis=0)
        start = len(m.points)
        m.loft(rings, region, n, caps=(True, True))
        for i in range(start, len(m.points)):
            m.uvs[i] = m.uv(region, u, v, exact=True)

    def into(self, m, level, region, skin, place=lambda p: p, mirror=None, turn=None):
        """Adds it to a model. `skin` maps a point at rest to its bones; `place`
        moves the points; `turn` is what `place` does to directions."""
        p, f, uv = self.levels[min(level, len(self.levels) - 1)]
        n = self.clay.slope(p, 0.002)
        for s in (1, -1) if (mirror is None and self.half) else (mirror or 1,):
            flip = vec(s, 1, 1)
            made = {}
            for t, u in zip(f, uv):
                face = []
                for i, c in zip(t, u):
                    # The seam is one row of points, so that light runs over it.
                    key = (i, round(c[0], 5), round(c[1], 5))
                    if key not in made:
                        q = place(p[i] * flip)
                        made[key] = m.vertex(q, m.uv(region, *c, exact=True), skin(p[i] * flip))
                        m.normals[made[key]] = turn @ (n[i] * flip) if turn is not None else n[i] * flip
                    face.append(made[key])
                m.faces.append(tuple(face if s > 0 else reversed(face)))
