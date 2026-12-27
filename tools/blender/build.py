"""Builds the ashigaru: models, textures and animation.

    blender -b --factory-startup -P tools/blender/build.py [-- --preview DIR]

Writes assets/models/ashigaru_<weapon>_<level>.glb, assets/textures/ashigaru_*
and assets/models/ashigaru.ron. With --preview it also renders the models in
several poses to DIR, and saves an .blend file to look around in.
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

import atlas  # noqa: E402
import motion  # noqa: E402
from ashigaru import WEAPONS, build  # noqa: E402
from bcn import BC3_SRGB, RGBA8_UNORM, RGBA16_FLOAT, bc3, ktx2  # noqa: E402
from skeleton import BONES, REST  # noqa: E402

ASSETS = HERE.parents[1] / "assets"
LEVELS = 4


def occlusion(obj, rays=48, reach=0.45):
    """How much sky each vertex sees, near the body: 0..1."""
    mesh = obj.data
    points = [v.co.copy() for v in mesh.vertices]
    # Weapons are modelled at the origin; they would shade the feet.
    body = [p for p in mesh.polygons if all(skin_of(mesh, v)[0] < BONES.index("weapon") for v in p.vertices)]
    tree = BVHTree.FromPolygons(points, [tuple(p.vertices) for p in body])
    rnd = random.Random(7)
    dirs = []
    while len(dirs) < rays:
        d = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1)))
        if 0.1 < d.length < 1:
            dirs.append(d.normalized())
    out = []
    for v in mesh.vertices:
        if skin_of(mesh, v.index)[0] >= BONES.index("weapon"):
            out.append(1.0)
            continue
        seen = total = 0.0
        for d in dirs:
            c = d.dot(v.normal)
            if c <= 0.05:
                continue
            total += c
            hit = tree.ray_cast(v.co + v.normal * 0.006, d, reach)
            seen += c * (min(hit[3] / reach, 1.0) if hit[0] else 1.0)
        out.append(seen / max(total, 1e-6))
    return out


def skin_of(mesh, vertex):
    return mesh.attributes["skin"].data[vertex].vector


def make_object(name, shape):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(shape.points, [], shape.faces)
    skins = mesh.attributes.new("skin", "FLOAT_VECTOR", "POINT")
    for d, s in zip(skins.data, shape.skins):
        d.vector = s
    uv, bones = mesh.uv_layers.new(name="UVMap"), mesh.uv_layers.new(name="Bones")
    for loop in mesh.loops:
        uv.data[loop.index].uv = shape.uvs[loop.vertex_index]
        a, b, w = shape.skins[loop.vertex_index]
        # Bone pair and weight. The exporter turns v upside down.
        bones.data[loop.index].uv = (a + 32 * b, 1 - w)
    mesh.validate()
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(50))
    shade = occlusion(obj)
    color = mesh.color_attributes.new("Shade", "FLOAT_COLOR", "POINT")
    for d, s in zip(color.data, shade):
        d.color = (s, s, s, 1)
    mesh.color_attributes.active_color = color
    return obj


def triangles(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def export(obj, path):
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.export_scene.gltf(
        filepath=str(path), export_format="GLB", use_selection=True, export_materials="NONE", export_animations=False, export_skins=False,
        export_vertex_color="ACTIVE", export_all_vertex_colors=False, export_texcoords=True, export_normals=True, export_yup=True,
    )


def halve(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def write_textures():
    color, surface = atlas.paint()
    linear = lambda c: np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    srgb = lambda c: np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)
    color = np.dstack([linear(color[..., :3]), color[..., 3]])
    colors, surfaces = [], []
    # Smaller levels than 32 texels would mix the regions into one brown.
    for _ in range(6):
        colors.append(bc3(np.dstack([srgb(color[..., :3]), color[..., 3]]) * 255))
        surfaces.append(np.round(surface * 255).astype("uint8").tobytes())
        color, surface = halve(color), halve(surface)
    ktx2(ASSETS / "textures/ashigaru_color.ktx2", BC3_SRGB, atlas.SIZE, colors, 1)
    ktx2(ASSETS / "textures/ashigaru_surface.ktx2", RGBA8_UNORM, atlas.SIZE, surfaces, 1)


def write_animation():
    """One row per frame, three texels per bone: the rows of its matrix."""
    # Blender's z up, y forward to the game's y up, -z forward.
    turn = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]], float)
    rows, table = [], []
    for kind in WEAPONS:
        clips = []
        for (name, frames, loops), (_, m) in zip(motion.CLIPS, motion.bake(kind)):
            g = np.concatenate([turn @ m[..., :3] @ turn.T, (turn @ m[..., 3:])], axis=-1)
            clips.append(f"(name: \"{name}\", first: {sum(len(r) for r in rows)}, frames: {frames}, loops: {str(loops).lower()}, stride: {motion.STRIDE.get(name, 0.0)})")
            rows.append(g.reshape(frames, -1, 4))
        table.append(f"        \"{kind}\": [\n            " + ",\n            ".join(clips) + ",\n        ],\n")
    data = np.concatenate(rows).astype("<f2")
    ktx2(ASSETS / "textures/ashigaru_anim.ktx2", RGBA16_FLOAT, (data.shape[1], data.shape[0]), [data.tobytes()], 1)
    text = "// Written by tools/blender/build.py: where each clip lies in ashigaru_anim.ktx2.\n"
    text += f"(\n    bones: {len(BONES)},\n    clips: {{\n{''.join(table)}    }},\n)\n"
    (ASSETS / "models/ashigaru.ron").write_text(text)
    return data.shape


def reach_report():
    """Worst distance between a hand and the grip it should be on."""
    for kind in WEAPONS:
        worst = {}
        for name, n, _ in motion.CLIPS:
            for i in range(n):
                p = motion.clip_pose(kind, name, i / n)
                s = motion.solve(kind, p)
                for side in "rl":
                    if p["grip_" + side] == 1:
                        held = p["at"] + s["weapon"][0] @ np.array([0, 0, p["along_" + side]])
                        worst[name] = max(worst.get(name, 0), abs(np.linalg.norm(held - s["hand_" + side][1]) - 0.055))
        print("hand off the grip, cm:", kind, {k: round(v * 100, 1) for k, v in worst.items() if v > 0.02})


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    (ASSETS / "models").mkdir(exist_ok=True)
    objects = {}
    for kind in WEAPONS:
        for level in range(LEVELS):
            obj = make_object(f"ashigaru_{kind}_{level}", build(kind, level))
            export(obj, ASSETS / f"models/{obj.name}.glb")
            objects[kind, level] = obj
            print(f"{obj.name}: {triangles(obj)} triangles")
    write_textures()
    print("animation texture:", write_animation())
    reach_report()
    if "--preview" in args:
        import preview

        preview.render(Path(args[args.index("--preview") + 1]), objects)


main()
