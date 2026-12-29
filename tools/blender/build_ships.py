"""Builds the warships: models, their textures and where men stand on them.

    blender -b --factory-startup -P tools/blender/build_ships.py [-- --preview DIR] [--only kobaya,atakebune]

Writes assets/models/ship_<name>_<level>.glb, assets/textures/ships_*.ktx2 and
assets/naval/decks.ron, which naval_core reads.
"""
import math
import random
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "textures")]

import ship_paint  # noqa: E402
from bcn import BC3_SRGB, BC3_UNORM, bc3, ktx2  # noqa: E402
from export import ASSETS, export, linear, srgb, triangles  # noqa: E402
from ships import CLOTH, LEVELS, OAR, SAIL, SHIPS  # noqa: E402


def shading(m):
    """How much sky each vertex sees: 0..1. What moves shades nothing."""
    still = [f for f in m.faces if m.moves[f[0]][0] < 32]
    tree = BVHTree.FromPolygons(m.points, still)
    rnd = random.Random(7)
    dirs = []
    while len(dirs) < 40:
        d = Vector([rnd.uniform(-1, 1) for _ in range(3)])
        if 0.1 < d.length < 1:
            dirs.append(d.normalized())
    out = []
    for p, n, (kind, _) in zip(m.points, m.normals, m.moves):
        if kind >= 32:
            out.append(1.0)
            continue
        p, n, seen, total = Vector(p), Vector(n), 0.0, 0.0
        for d in dirs:
            c = d.dot(n)
            if c > 0.05:
                total += c
                hit = tree.ray_cast(p + n * 0.03 + d * 0.02, d, 3.0)
                seen += c * (min(hit[3] / 3.0, 1.0) if hit[0] else 1.0)
        out.append(0.28 + 0.72 * seen / max(total, 1e-6))
    return out


def make_object(name, m):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(m.points, [], m.faces)
    uv, moves = mesh.uv_layers.new(name="UVMap"), mesh.uv_layers.new(name="Moves")
    for loop in mesh.loops:
        u, v = m.uvs[loop.vertex_index]
        uv.data[loop.index].uv = (u, 1 - v)  # the exporter turns v upside down
        kind, lever = m.moves[loop.vertex_index]
        moves.data[loop.index].uv = (kind, 1 - lever)
    color = mesh.color_attributes.new("Shade", "FLOAT_COLOR", "POINT")
    for d, shade, gone in zip(color.data, shading(m), m.breaks):
        d.color = (shade, gone, 0, 1)
    mesh.color_attributes.active_color = color
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.normals_split_custom_set_from_vertices(m.normals)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def halve(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def write_textures(colors, surfaces):
    count = 8
    chains = []
    for img, is_color in [(c, True) for c in colors] + [(s, False) for s in surfaces]:
        img = np.dstack([linear(img[..., :3]), img[..., 3]]) if is_color else img
        chain = []
        for _ in range(count):
            chain.append(bc3((np.dstack([srgb(img[..., :3]), img[..., 3]]) if is_color else img) * 255))
            img = halve(img)
        chains.append(chain)
    n = len(colors)
    level = lambda part, k: b"".join(c[k] for c in part)
    for name, fmt, part in (("ships_color", BC3_SRGB, chains[:n]), ("ships_surface", BC3_UNORM, chains[n:])):
        ktx2(ASSETS / f"textures/{name}.ktx2", fmt, ship_paint.N, [level(part, k) for k in range(count)], n)


def write_decks(decks):
    f = lambda v: f"{v:.2f}"
    row = lambda v: "(" + ", ".join(f(k) for k in v) + ")"
    lines = ["// Written by tools/blender/build_ships.py: where men stand on each ship, in metres", "// from its middle at the waterline: x to starboard, y to the bow, z up.", "{"]
    for name, d in decks.items():
        lines.append(f'    "{name}": (')
        lines.append("        " + " ".join(f"{k}: {f(d[k])}," for k in ("length", "beam", "draught", "deck", "bulwark", "half", "bow", "stern")) + f" oars: {d['oars']},")
        lines.append("        // What stands on the deck: left, aft, right, fore.")
        lines.append("        blocks: [" + ", ".join(row(b) for b in d["blocks"]) + "],")
        lines.append("        guns: [" + ", ".join(row(g) for g in d["guns"]) + "],")
        lines.append("        // x, y, z and which rail it is at: 1 starboard, -1 port, 0 neither.")
        lines.append("        stations: [")
        s = d["stations"]
        for k in range(0, len(s), 6):
            lines.append("            " + " ".join(row(p) + "," for p in s[k : k + 6]))
        lines += ["        ],", "    ),"]
    (ASSETS / "naval").mkdir(exist_ok=True)
    (ASSETS / "naval/decks.ron").write_text("\n".join(lines + ["}"]) + "\n")


def materials(colors, clan):
    """One plain material per layer, for the pictures."""
    out = []
    for name, img in zip(ship_paint.LAYERS, colors):
        n = ship_paint.N
        image = bpy.data.images.new(name, n, n, alpha=True)
        image.alpha_mode = "CHANNEL_PACKED"
        dyed = img.copy()
        dyed[..., :3] *= 1 - img[..., 3:] + img[..., 3:] * np.array(clan)
        dyed[..., 3] = 1
        image.pixels.foreach_set(np.asarray(dyed[::-1], np.float32).ravel())
        image.pack()
        mat = bpy.data.materials.new(name)
        mat.use_nodes = True
        nodes, links = mat.node_tree.nodes, mat.node_tree.links
        tex, shade, sep, mul = nodes.new("ShaderNodeTexImage"), nodes.new("ShaderNodeVertexColor"), nodes.new("ShaderNodeSeparateColor"), nodes.new("ShaderNodeVectorMath")
        tex.image, shade.layer_name, mul.operation = image, "Shade", "SCALE"
        links.new(shade.outputs["Color"], sep.inputs["Color"])
        links.new(tex.outputs["Color"], mul.inputs[0])
        links.new(sep.outputs["Red"], mul.inputs["Scale"])
        links.new(mul.outputs[0], nodes["Principled BSDF"].inputs["Base Color"])
        nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.75
        out.append(mat)
    return out


def preview(out, objects, colors):
    from preview import scene_setup, shot

    out.mkdir(parents=True, exist_ok=True)
    scene_setup()
    sea = bpy.context.object
    sea.scale = (20, 20, 1)
    bsdf = sea.data.materials[0].node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value, bsdf.inputs["Roughness"].default_value = (0.02, 0.07, 0.09, 1), 0.25
    mats = materials(colors, (0.72, 0.10, 0.08))
    for o in objects.values():
        o.hide_render = True
        for mat in mats:
            o.data.materials.append(mat)
        moves = o.data.uv_layers["Moves"].data
        for p in o.data.polygons:
            p.material_index = round(moves[p.loop_start].uv[0]) % 32
    def show(name, level, at):
        o = objects[name, level]
        o.location, o.hide_render = at, False
        return o
    names = [n for n in SHIPS if (n, 0) in objects and n not in ("wreck", "standard")]
    for name in names:
        o = show(name, 0, (0, 0, 0))
        size = o.dimensions.y
        shot(out / f"{name}.png", (0, 0, size * 0.12), size * 1.75, 0.22, 0.75, (1600, 1000))
        shot(out / f"{name}_stern.png", (0, 0, size * 0.12), size * 1.6, 0.55, 2.6, (1600, 1000))
        o.hide_render = True
        gap = size * 0.75
        for level in range(LEVELS):
            show(name, level, ((level - 1.5) * gap, 0, 0))
        shot(out / f"{name}_levels.png", (0, 0, size * 0.1), size * 5.5, 0.3, 0.4, (1800, 700))
        for level in range(LEVELS):
            objects[name, level].hide_render = True
    for k, name in enumerate(names):
        show(name, 0, ((k - 1.5) * 20, 0, 0))
    shot(out / "fleet.png", (0, 0, 4), 110, 0.25, 0.35, (1800, 900))


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    only = args[args.index("--only") + 1].split(",") if "--only" in args else list(SHIPS)
    objects, decks = {}, {}
    for name, build in SHIPS.items():
        for level in range(LEVELS):
            m, deck = build(level)
            if deck and level == 0:
                decks[name] = deck
            if name in only:
                obj = make_object(f"ship_{name}_{level}", m)
                export(obj, ASSETS / f"models/{obj.name}.glb")
                objects[name, level] = obj
        if name in only:
            print(f"{name}: triangles", [triangles(objects[name, k]) for k in range(LEVELS)])
    write_decks(decks)
    colors, surfaces = ship_paint.paint()
    write_textures(colors, surfaces)
    if "--preview" in args:
        preview(Path(args[args.index("--preview") + 1]), objects, colors)


main()
