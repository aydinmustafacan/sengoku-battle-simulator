"""Builds soldiers and horses: models, textures and animation.

    blender -b --factory-startup -P tools/blender/build.py [-- --close DIR | --preview DIR [--only defend,death3] | --wiki [--only hatamoto,bow_cavalry]]

Writes assets/models/<model>_<level>.glb, assets/textures/soldiers_*,
assets/models/soldiers.ron and the portraits on the unit cards. With --preview it also renders the models in
several poses to DIR, --close everybody's head and hands. It and saves an .blend file to look around in.
With --wiki it writes nothing but the wiki's pictures and the textures of its 3D view, to assets/wiki.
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
import horse  # noqa: E402
import motion  # noqa: E402
from soldiers import MODELS, build  # noqa: E402
from bcn import BC3_SRGB, BC3_UNORM, RGBA16_FLOAT, bc3, ktx2  # noqa: E402
from export import ASSETS, export, linear, srgb, triangles  # noqa: E402
from skeleton import BONES, PROPS, REST  # noqa: E402

LEVELS = 5


def occlusion(obj, pieces, regions, rays=48, reach=0.45):
    """How much sky each vertex sees, near the body: 0..1."""
    mesh = obj.data
    points = [v.co.copy() for v in mesh.vertices]
    # Weapons are modelled at the origin; they would shade the feet.
    # Arms hang beside the body only at rest, and would be black when raised.
    # At rest a rider stands inside his horse, so neither shades the other.
    def part(vertex):
        name = BONES[round(skin_of(mesh, vertex)[0])]
        return "prop" if name in PROPS else "horse" if name.startswith("h_") else "arm" if name[:4] in ("arm_", "fore", "hand") else "man"

    parts = [part(v.index) for v in mesh.vertices]
    # A hat must not shade the head of a man who has none: what only some wear
    # is in the way of nothing but itself.
    trees = {}

    def tree(of, piece):
        if (of, piece) not in trees:
            # Tassels and hair swing about, so their shade can't be baked either.
            loose = ("cord", "mane") if of == "horse" else ()
            inside = [tuple(p.vertices) for p in mesh.polygons if regions[p.vertices[0]] not in loose and all(parts[v] == of and pieces[v] in (0, piece) for v in p.vertices)]
            trees[of, piece] = BVHTree.FromPolygons(points, inside or [(0, 0, 0)])
        return trees[of, piece]

    rnd = random.Random(7)
    dirs = []
    while len(dirs) < rays:
        d = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1)))
        if 0.1 < d.length < 1:
            dirs.append(d.normalized())
    out = []
    for v in mesh.vertices:
        if parts[v.index] == "prop":
            out.append(1.0)
            continue
        seen = total = 0.0
        for d in dirs:
            c = d.dot(v.normal)
            if c <= 0.05:
                continue
            total += c
            hit = tree(parts[v.index], pieces[v.index]).ray_cast(v.co + v.normal * 0.006, d, reach)
            seen += c * (min(hit[3] / reach, 1.0) if hit[0] else 1.0)
        # Limbs move: what is black at rest is not so for long.
        out.append(0.22 + 0.78 * seen / max(total, 1e-6))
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
        bones.data[loop.index].uv = (a + 64 * b, 1 - w)
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(50))
    if shape.normals:
        # Zero leaves a vertex the normal of its triangles.
        mesh.normals_split_custom_set_from_vertices([tuple(shape.normals.get(i, (0, 0, 0))) for i in range(len(shape.points))])
    shade = occlusion(obj, shape.parts, shape.regions)
    color = mesh.color_attributes.new("Shade", "FLOAT_COLOR", "POINT")
    # Red: occlusion. Green: 1 on a horse's coat, a half on its mane and tail.
    # Blue: what only some wear, in sixteenths. Alpha: how loose the mane and
    # tail are, or a man's skirts and other cloth that hangs.
    for d, s, region, part, p, loose in zip(color.data, shade, shape.regions, shape.parts, shape.points, shape.loose):
        d.color = (s, {"horse": 1.0, "mane": 0.5}.get(region, 0.0), part / 16, horse.loose(np.array(p)) if region == "mane" else 0 if region == "horse" else loose)
    mesh.color_attributes.active_color = color
    return obj


def halve(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def crisp(a, much=0.6):
    """Half the size, with the contrast that plain averaging loses. No texel
    leaves the range of the four it stands for, so nothing rings and no region
    bleeds into the next."""
    small = halve(a)
    padded = np.pad(small, ((1, 1), (1, 1), (0, 0)), mode="edge")
    around = (padded[:-2, 1:-1] + padded[2:, 1:-1] + padded[1:-1, :-2] + padded[1:-1, 2:]) / 4
    four = np.stack([a[::2, ::2], a[1::2, ::2], a[::2, 1::2], a[1::2, 1::2]])
    return np.clip(small + much * (small - around), four.min(0), four.max(0))


def write_textures():
    color, surface = atlas.paint()
    color = np.dstack([linear(color[..., :3]), color[..., 3]])
    colors, surfaces = [], []
    # Smaller levels than these would mix the regions into one brown.
    for _ in range(7):
        colors.append(bc3(np.dstack([srgb(color[..., :3]), color[..., 3]]) * 255))
        # Normal in alpha and green, which BC3 keeps best; roughness, metal.
        surfaces.append(bc3(surface[..., [2, 1, 3, 0]] * 255))
        # Lacing, rivets and splints must survive on men who are small.
        color, surface = crisp(color), crisp(surface)
    ktx2(ASSETS / "textures/soldiers_color.ktx2", BC3_SRGB, (atlas.W * atlas.FINE, atlas.H * atlas.FINE), colors, 1)
    ktx2(ASSETS / "textures/soldiers_surface.ktx2", BC3_UNORM, (atlas.W * atlas.FINE, atlas.H * atlas.FINE), surfaces, 1)


def write_animation():
    """One row per frame, three texels per bone: the rows of its matrix."""
    # Blender's z up, y forward to the game's y up, -z forward.
    turn = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]], float)
    rows, table, clips_of = [], [], {}
    for kind in dict.fromkeys(moves for moves, _ in MODELS.values()):
        clips = clips_of[kind] = []
        for (name, frames, loops), (_, m) in zip(motion.clips(kind), motion.bake(kind)):
            if m is None:
                # The rows of the clip that it repeats.
                same = next(c for c in clips if f'"{motion.same_as(kind, name)}"' in c)
                clips.append(same.replace(motion.same_as(kind, name), name, 1))
                continue
            g = np.concatenate([turn @ m[..., :3] @ turn.T, (turn @ m[..., 3:])], axis=-1)
            clips.append(f"(name: \"{name}\", first: {sum(len(r) for r in rows)}, frames: {frames}, loops: {str(loops).lower()}, stride: {motion.stride(kind, name)})")
            rows.append(g.reshape(frames, -1, 4))
    for model, (kind, _) in MODELS.items():
        clips = clips_of[kind]
        table.append(f"        \"{model}\": [\n            " + ",\n            ".join(clips) + ",\n        ],\n")
    data = np.concatenate(rows).astype("<f2")
    ktx2(ASSETS / "textures/soldiers_anim.ktx2", RGBA16_FLOAT, (data.shape[1], data.shape[0]), [data.tobytes()], 1)
    text = "// Written by tools/blender/build.py: where each clip lies in soldiers_anim.ktx2.\n"
    text += f"(\n    bones: {len(BONES)},\n    clips: {{\n{''.join(table)}    }},\n)\n"
    (ASSETS / "models/soldiers.ron").write_text(text)
    return data.shape


def reach_report():
    """Worst distance between a hand and the grip it should be on."""
    for kind in dict.fromkeys(moves for moves, _ in MODELS.values()):
        worst = {}
        for name, n, _ in motion.clips(kind):
            for i in range(n):
                p = motion.clip_pose(kind, name, i / n)
                s = motion.solve(kind, p)
                for side in "rl":
                    if p["grip_" + side] == 1:
                        held = s["weapon"][1] + s["weapon"][0] @ np.array([0, 0, p["along_" + side]])
                        worst[name] = max(worst.get(name, 0), abs(np.linalg.norm(held - s["hand_" + side][1]) - np.linalg.norm(motion.PALM)))
        print("hand off the grip, cm:", kind, {k: round(v * 100, 1) for k, v in worst.items() if v > 0.02})


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    only = args[args.index("--only") + 1].split(",") if "--only" in args else None
    if "--motion" in args:
        print("animation texture:", write_animation())
        reach_report()
        if "--preview" in args:
            import preview

            objects = {(kind, 0): make_object(f"{kind}_0", build(kind, 0)) for kind in MODELS}
            preview.render(Path(args[args.index("--preview") + 1]), objects, only)
        return
    if "--wiki" in args:
        import wiki

        wiki.render(ASSETS / "wiki", lambda kind: make_object(kind, build(kind, 0)), only)
        return
    (ASSETS / "models").mkdir(exist_ok=True)
    objects = {}
    for kind in MODELS:
        for level in range(LEVELS):
            obj = make_object(f"{kind}_{level}", build(kind, level))
            export(obj, ASSETS / f"models/{obj.name}.glb")
            objects[kind, level] = obj
            print(f"{obj.name}: {triangles(obj)} triangles")
    write_textures()
    print("animation texture:", write_animation())
    reach_report()
    import portraits

    portraits.render(ASSETS / "textures/portraits.png", objects)
    if "--close" in args:
        import preview

        preview.close(Path(args[args.index("--close") + 1]), objects)
    if "--preview" in args:
        import preview

        preview.render(Path(args[args.index("--preview") + 1]), objects, only)


main()
