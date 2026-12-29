"""Builds the parts of castles and the engines that break them.

    blender -b --factory-startup -P tools/blender/build_castle.py [-- --preview DIR] [--only tower,ram] [--no-textures]

Writes assets/models/<part>_<which>_<level>.glb and assets/siege/pieces.ron,
which sim_core reads, and assets/textures/castle_*.ktx2. What those don't show
comes from the plants' texture (build_nature.py).
"""
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "textures")]

import castle_paint  # noqa: E402
import foliage  # noqa: E402
from bcn import BC3_SRGB, BC5_UNORM, bc3, bc5, ktx2  # noqa: E402
from build_nature import make_object, plant_material  # noqa: E402
from castle import BASE, CELL, GATE_CELLS, HEIGHTS, KEEPS, PARTS, RAMP_RUN  # noqa: E402
from castle_yard import YARD  # noqa: E402
from export import ASSETS, export, linear, srgb, triangles  # noqa: E402
from nature import LEVELS  # noqa: E402

ALL = PARTS | YARD


def pieces():
    keeps = ", ".join(f"{f[-1][2] + f[-1][3] + 4.0:.1f}" for f in KEEPS)
    return f"""// Written by tools/blender/build_castle.py: the measures that the models and the
// simulation must agree on, in metres.
(
    cell: {CELL},
    // What walls can be high.
    heights: ({", ".join(map(str, HEIGHTS))}),
    // Cells a gate is wide, and how far its ramp runs out per metre of height.
    gate_cells: {GATE_CELLS},
    ramp_run: {RAMP_RUN},
    parapet: 1.6,
    barricade: 1.35,
    gatehouse: 9.0,
    tower: 10.0,
    // By the keep's shape: three storeys, then five.
    keeps: ({keeps}),
    keep_cells: 5,
    tower_cells: 2,
)
"""


def halve(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def write_textures():
    count = castle_paint.N.bit_length()
    colors, normals = [], []
    for layer, size in castle_paint.paint():
        img, slope = layer.image(), layer.slopes(*size)
        img = np.dstack([linear(img[..., :3]), img[..., 3]])
        color, normal = [], []
        for k in range(count):
            color.append(bc3(np.dstack([srgb(img[..., :3]), img[..., 3]]) * 255))
            normal.append(bc5(slope * 255))
            if k + 1 < count:
                img, slope = halve(img), halve(slope)
        colors.append(color)
        normals.append(normal)
    for name, fmt, part in (("castle_color", BC3_SRGB, colors), ("castle_normal", BC5_UNORM, normals)):
        ktx2(ASSETS / f"textures/{name}.ktx2", fmt, castle_paint.N, [b"".join(c[k] for c in part) for k in range(count)], len(part))


def materials():
    """How the previews paint each layer: the atlas, then those of castle_paint."""
    out = [plant_material(foliage.paint())]
    for name, (layer, _) in zip(castle_paint.LAYERS, castle_paint.paint()):
        mat = out[0].copy()
        mat.name = name
        n = castle_paint.N
        img = bpy.data.images.new(name, n, n, alpha=True)
        pixels = layer.image()
        pixels[..., 3] = 1
        img.pixels.foreach_set(np.asarray(pixels[::-1], np.float32).ravel())
        img.pack()
        next(k for k in mat.node_tree.nodes if k.type == "TEX_IMAGE").image = img
        out.append(mat)
    return out


def dress(data, mats):
    for mat in mats:
        data.materials.append(mat)
    passes = data.uv_layers["Passes"].data
    for p in data.polygons:
        p.material_index = round(passes[p.loop_start].uv[0]) // 4


def lay_out(objects, mats, items):
    made = []
    for name, which, at, turn in items:
        c = objects[name, which, 0].copy()
        c.location, c.rotation_euler, c.hide_render = Vector(at), (0, 0, turn), False
        c.data = c.data.copy()
        dress(c.data, mats)
        bpy.context.collection.objects.link(c)
        made.append(c)
    return made


def preview(out, objects):
    from preview import scene_setup, shot

    out.mkdir(parents=True, exist_ok=True)
    scene_setup()
    mats = materials()
    for o in objects.values():
        o.hide_render = True
    for name, which in dict.fromkeys((n, w) for n, w, _ in objects):
        size = max(max(abs(v) for v in corner) for corner in objects[name, which, 0].bound_box)
        made = lay_out(objects, mats, [(name, which, (0, 0, 0), 0)])
        low = min(c[2] for c in objects[name, which, 0].bound_box)
        for o in made:
            o.location.z = -low if low < -1 else 0
        shot(out / f"{name}_{which}.png", (0, 0, 0 if size < 14 else size * 0.3), size * 3.6 + 2, 0.35, 0.6, (900, 760))
        for o in made:
            bpy.data.objects.remove(o)
    if len(objects) < sum(n for _, n in ALL.values()) * LEVELS:
        return
    # Two storeys of a castle put together.
    items = []
    def storey(half, z, shape, gate):
        for k in range(-half, half):
            x = (k + 0.5) * CELL
            for turn, (cx, cy) in ((0, (x, half * CELL + 2)), (np.pi, (-x, -half * CELL - 2)), (np.pi / 2, (-half * CELL - 2, x)), (-np.pi / 2, (half * CELL + 2, -x))):
                if turn == 0 and gate and k in (-1, 0):
                    continue
                if not (turn == 0 and gate and k in (-2, 1)):
                    items.append(("stone_wall", shape, (cx, cy, z), turn))
                items.append(("parapet", 0, (cx, cy, z), turn))
        e = half * CELL + 2
        for turn, (cx, cy) in ((0, (e, e)), (np.pi / 2, (-e, e)), (np.pi, (-e, -e)), (-np.pi / 2, (e, -e))):
            items.append(("stone_corner", shape, (cx, cy, z), turn))
        t = half * CELL - 4
        for turn, (cx, cy) in ((0, (t, t)), (np.pi / 2, (-t, t)), (np.pi, (-t, -t)), (-np.pi / 2, (t, -t))):
            items.append(("tower", 0, (cx, cy, z), turn))
        if gate:
            items.append(("gatehouse", 0, (0, half * CELL + 2, z), 0))
            items.append(("ramp", shape, (0, half * CELL + 4, z), 0))
    storey(13, 0, 1, True)
    storey(6, 4, 0, True)
    items.append(("tenshu", 1, (0, -8, 4), 0))
    items.append(("ladder", 1, (30, 54, 0), 0))
    for k, name in enumerate(("cannon", "mangonel", "ram")):
        items.append((name, 0, (-34 + 14 * k, 82, -8), np.pi))
    lay_out(objects, mats, items)
    shot(out / "castle.png", (0, 0, 4), 190, 0.45, 0.6, (1800, 1100))
    shot(out / "castle_gate.png", (0, 56, 0), 60, 0.22, 0.4, (1800, 1100))


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    only = args[args.index("--only") + 1].split(",") if "--only" in args else ALL
    objects = {}
    for name, (shape, count) in ALL.items():
        if name not in only:
            continue
        for which in range(count):
            for level in range(LEVELS):
                obj = make_object(f"{name}_{which}_{level}", shape(level, which + 1))
                export(obj, ASSETS / f"models/{obj.name}.glb")
                objects[name, which, level] = obj
            print(f"{name}_{which}: triangles", [triangles(objects[name, which, k]) for k in range(LEVELS)])
    (ASSETS / "siege").mkdir(exist_ok=True)
    (ASSETS / "siege/pieces.ron").write_text(pieces())
    if "--no-textures" not in args:
        write_textures()
    if "--preview" in args:
        preview(Path(args[args.index("--preview") + 1]), objects)


main()
