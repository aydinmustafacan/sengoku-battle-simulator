"""Builds trees, undergrowth, reeds, rocks and buildings.

    blender -b --factory-startup -P tools/blender/build_nature.py [-- --preview DIR] [--only crag,rock]

Writes assets/models/<plant>_<which>_<level>.glb and assets/textures/foliage*.ktx2.
"""
import math
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "textures")]

import foliage  # noqa: E402
from bcn import BC3_SRGB, BC5_UNORM, bc3, bc5, ktx2  # noqa: E402
from export import ASSETS, export, linear, srgb, triangles  # noqa: E402
from buildings import BUILDINGS  # noqa: E402
from nature import LEVELS, PLANTS, SHADOW  # noqa: E402

MODELS = PLANTS | BUILDINGS


def make_object(name, plant):
    mesh = bpy.data.meshes.new(name)
    faces = [f for f in plant.faces if len({tuple(np.round(plant.points[i], 5)) for i in f}) > 2]
    mesh.from_pydata(plant.points, [], faces)
    uv, passes = mesh.uv_layers.new(name="UVMap"), mesh.uv_layers.new(name="Passes")
    for loop in mesh.loops:
        uv.data[loop.index].uv = plant.uvs[loop.vertex_index]
        a, b = plant.passes[loop.vertex_index]
        passes.data[loop.index].uv = (a, 1 - b)  # the exporter turns v upside down
    color = mesh.color_attributes.new("Shade", "FLOAT_COLOR", "POINT")
    for d, c in zip(color.data, plant.colors):
        d.color = c
    mesh.color_attributes.active_color = color
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.normals_split_custom_set_from_vertices(plant.normals)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def write_textures(color, slopes):
    img = np.dstack([linear(color[..., :3]), color[..., 3]])
    levels = [bc3(np.dstack([srgb(m[..., :3]), m[..., 3]]) * 255) for m in foliage.mips(img, 6)]
    ktx2(ASSETS / "textures/foliage.ktx2", BC3_SRGB, (foliage.W, foliage.H), levels, 1)
    # Weighted by where there is leaf, or the gaps would flatten it.
    a, slopes = color[..., 3:] + 0.02, slopes.copy()
    levels = []
    for _ in range(6):
        levels.append(bc5((np.clip(slopes, -1, 1) * 0.5 + 0.5) * 255))
        quad = lambda v: (v[::2, ::2] + v[1::2, ::2] + v[::2, 1::2] + v[1::2, 1::2]) / 4
        slopes, a = quad(slopes * a) / quad(a), quad(a)
    ktx2(ASSETS / "textures/foliage_normal.ktx2", BC5_UNORM, (foliage.W, foliage.H), levels, 1)


def plant_material(color):
    """How the previews paint what uses the atlas."""
    img = bpy.data.images.new("foliage", foliage.W, foliage.H, alpha=True)
    img.alpha_mode = "CHANNEL_PACKED"
    img.pixels.foreach_set(np.asarray(color[::-1], np.float32).ravel())
    img.pack()
    mat = bpy.data.materials.new("foliage")
    mat.use_nodes = True
    n, l = mat.node_tree.nodes, mat.node_tree.links
    bsdf, tex, shade, sep, mul = n["Principled BSDF"], n.new("ShaderNodeTexImage"), n.new("ShaderNodeVertexColor"), n.new("ShaderNodeSeparateColor"), n.new("ShaderNodeVectorMath")
    tex.image, shade.layer_name, mul.operation = img, "Shade", "SCALE"
    l.new(shade.outputs["Color"], sep.inputs["Color"])
    l.new(tex.outputs["Color"], mul.inputs[0])
    l.new(sep.outputs["Red"], mul.inputs["Scale"])
    l.new(mul.outputs[0], bsdf.inputs["Base Color"])
    cut = n.new("ShaderNodeMath")
    cut.operation = "GREATER_THAN"
    l.new(tex.outputs["Alpha"], cut.inputs[0])
    l.new(cut.outputs[0], bsdf.inputs["Alpha"])
    bsdf.inputs["Roughness"].default_value = 0.9
    return mat


def preview(out, objects, color):
    from preview import scene_setup, shot

    out.mkdir(parents=True, exist_ok=True)
    scene_setup()
    mat = plant_material(color)
    for o in objects.values():
        o.hide_render = True
    gaps = {"cedar": 5, "pine": 5, "broadleaf": 5.5, "bush": 2.5, "reeds": 2.2, "rock": 2.8, "cherry": 6, "bamboo": 6, "fern": 2.8, "sapling": 2.4, "log": 5.5, "stump": 1.6, "grass": 4.5, "flowers": 4, "farmhouse": 15, "ruin": 15, "shrine": 8, "torii": 9, "fence": 6.6, "curtain": 18, "lantern": 1.6, "campfire": 2, "stack": 3, "palisade": 4.6, "bridge": 4.6, "pier": 4.6, "crag": 6.5, "maple": 6, "bare": 6, "wall": 4.6, "storehouse": 8, "well": 3.4, "cart": 4, "garden": 5.6, "command": 15, "nobori": 11, "castle": 17, "temple": 11}
    for name, which in dict.fromkeys((n, w) for n, w, _ in objects):
        made = []
        for level in range(LEVELS):
            c = objects[name, which, level].copy()
            c.data = c.data.copy()
            # Without what only casts shadows.
            keep = c.data.uv_layers["Passes"].data
            dead = {p.index for p in c.data.polygons if round(keep[p.loop_start].uv[0]) == SHADOW}
            import bmesh

            b = bmesh.new()
            b.from_mesh(c.data)
            b.faces.ensure_lookup_table()
            bmesh.ops.delete(b, geom=[b.faces[i] for i in dead], context="FACES")
            b.to_mesh(c.data)
            c.location, c.hide_render = Vector(((level - 1.5) * gaps[name], 0, 0)), False
            c.data.materials.append(mat)
            bpy.context.collection.objects.link(c)
            made.append(c)
        size = gaps[name]
        shot(out / f"{name}_{which}.png", (0, 0, size * (0.2 if name in BUILDINGS else 0.55)), size * 5.2, 0.25, 0.35 if name in BUILDINGS else 0.0, (1800, 760))
        for o in made:
            bpy.data.objects.remove(o)


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    objects = {}
    only = args[args.index("--only") + 1].split(",") if "--only" in args else MODELS
    for name, (shape, count) in MODELS.items():
        if name not in only:
            continue
        for which in range(count):
            for level in range(LEVELS):
                obj = make_object(f"{name}_{which}_{level}", shape(level, which + 1))
                export(obj, ASSETS / f"models/{obj.name}.glb")
                objects[name, which, level] = obj
            print(f"{name}_{which}: triangles", [triangles(objects[name, which, k]) for k in range(LEVELS)])
    color, slopes = foliage.paint_all()
    write_textures(color, slopes)
    if "--preview" in args:
        preview(Path(args[args.index("--preview") + 1]), objects, color)


if __name__ == "__main__":
    main()
