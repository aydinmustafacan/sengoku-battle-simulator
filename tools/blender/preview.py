"""Renders the models in some poses, coloured as in the game."""
import math

import bpy
import numpy as np
from mathutils import Vector

import atlas
import motion
from soldiers import MODELS

# What the paint of coat, dark points and mane is multiplied by, and how much
# white there is on face and legs: some of `coat_of` in soldier_model.wesl.
COATS = {
    "bay": ((0.40, 0.155, 0.060), (0.035, 0.030, 0.030), (0.038, 0.034, 0.034), 0.0),
    "buckskin": ((0.70, 0.420, 0.170), (0.040, 0.034, 0.032), (0.038, 0.034, 0.034), 0.0),
    "chestnut": ((0.42, 0.135, 0.046), (0.330, 0.105, 0.036), (0.900, 0.620, 0.330), 0.46),
    "white": ((1.30, 1.250, 1.160), (0.660, 0.620, 0.590), (1.250, 1.200, 1.100), 0.0),
}
# The horse that stands for all of a kind, on the unit cards and in the wiki.
HORSES = {"yari_cavalry": "bay", "bow_cavalry": "buckskin", "katana_cavalry": "chestnut", "general": "white"}
WHITE = (1.35, 1.28, 1.17, 1)
CLANS = [(0.62, 0.035, 0.025), (0.03, 0.07, 0.42)]


def image(name, pixels, srgb):
    img = bpy.data.images.new(name, atlas.W * atlas.FINE, atlas.H * atlas.FINE, alpha=True, float_buffer=False)
    img.colorspace_settings.name = "sRGB" if srgb else "Non-Color"
    img.alpha_mode = "CHANNEL_PACKED"
    img.pixels.foreach_set(np.asarray(pixels[::-1], np.float32).ravel())
    img.pack()
    return img


def material(clan, color, surface, coat="bay"):
    body_color, points_color, mane_color, marked = COATS[coat]
    body_color, points_color, mane_color = ((*c, 1) for c in (body_color, points_color, mane_color))
    mat = bpy.data.materials.new("clan")
    mat.use_nodes = True
    n, l = mat.node_tree.nodes, mat.node_tree.links
    bsdf = n["Principled BSDF"]
    c, s, shade = n.new("ShaderNodeTexImage"), n.new("ShaderNodeTexImage"), n.new("ShaderNodeVertexColor")
    c.image, s.image, shade.layer_name = color, surface, "Shade"
    tint = n.new("ShaderNodeMix")
    tint.data_type, tint.blend_type = "RGBA", "MULTIPLY"
    tint.inputs["B"].default_value = (*clan, 1)
    l.new(c.outputs["Color"], tint.inputs["A"])
    dark = n.new("ShaderNodeMix")
    dark.data_type, dark.blend_type = "RGBA", "MULTIPLY"
    dark.inputs["Factor"].default_value = 1
    parts = n.new("ShaderNodeSeparateColor")
    l.new(shade.outputs["Color"], parts.inputs["Color"])
    l.new(parts.outputs["Red"], dark.inputs["B"])
    # The horse. Green is 1 on its coat and a half on its mane;
    # the textures' alpha channels mean something else there, see horse_body.py.
    def math_node(kind, a, b, clamp=True):
        m = n.new("ShaderNodeMath")
        m.operation, m.use_clamp = kind, clamp
        for slot, value in zip(m.inputs, (a, b)):
            if isinstance(value, (int, float)):
                slot.default_value = value
            else:
                l.new(value, slot)
        return m.outputs["Value"]

    def mixed(kind, factor, a, b):
        m = n.new("ShaderNodeMix")
        m.data_type, m.blend_type = "RGBA", kind
        for slot, value in (("Factor", factor), ("A", a), ("B", b)):
            if isinstance(value, (int, float, tuple)):
                m.inputs[slot].default_value = value
            else:
                l.new(value, m.inputs[slot])
        return m.outputs["Result"]

    green = parts.outputs["Green"]
    hair, body = math_node("GREATER_THAN", green, 0.25), math_node("GREATER_THAN", green, 0.75)
    man = math_node("SUBTRACT", 1.0, hair)
    l.new(math_node("MULTIPLY", c.outputs["Alpha"], man), tint.inputs["Factor"])
    points = math_node("MULTIPLY", s.outputs["Alpha"], 1.4)
    fur = mixed("MIX", points, body_color, points_color)
    if marked:
        # The clan's share says how soon a place turns white.
        fur = mixed("MIX", math_node("MULTIPLY", math_node("SUBTRACT", c.outputs["Alpha"], 0.975 - marked), 20.0), fur, WHITE)
    fur = mixed("MIX", body, mane_color, fur)
    # Hooves and eyes have their own colour.
    fur = mixed("MIX", math_node("MULTIPLY", body, math_node("GREATER_THAN", s.outputs["Alpha"], 0.9)), fur, (1, 1, 1, 1))
    l.new(mixed("MULTIPLY", hair, tint.outputs["Result"], fur), dark.inputs["A"])
    l.new(math_node("MULTIPLY", s.outputs["Alpha"], man), bsdf.inputs["Metallic"])
    l.new(dark.outputs["Result"], bsdf.inputs["Base Color"])
    sep = n.new("ShaderNodeSeparateColor")
    l.new(s.outputs["Color"], sep.inputs["Color"])
    l.new(sep.outputs["Blue"], bsdf.inputs["Roughness"])
    # Threads, lacing, veins: the slopes that `bump` in soldier_model.wesl adds
    # to the normal, which is why the blue is 1.
    slopes, bump = n.new("ShaderNodeCombineColor"), n.new("ShaderNodeNormalMap")
    slopes.inputs["Blue"].default_value = 1
    bump.uv_map = "UVMap"
    l.new(sep.outputs["Red"], slopes.inputs["Red"])
    l.new(sep.outputs["Green"], slopes.inputs["Green"])
    l.new(slopes.outputs["Color"], bump.inputs["Color"])
    l.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    return mat


def posed(obj, model, clip, t, at, mat):
    kind = MODELS[model][0]
    copy = obj.copy()
    copy.data = obj.data.copy()
    bpy.context.collection.objects.link(copy)
    m = motion.skin_matrices(motion.solve(kind, motion.clip_pose(kind, clip, t)))
    for v, s in zip(copy.data.vertices, copy.data.attributes["skin"].data):
        a, b, w = s.vector
        p = np.array([*v.co, 1.0])
        v.co = Vector((m[round(a)] @ p) * (1 - w) + (m[round(b)] @ p) * w)
    copy.location, copy.hide_render = at, False
    copy.data.materials.clear()
    copy.data.materials.append(mat)
    return copy


def shot(path, target, distance, pitch, yaw, size, lens=50):
    scene = bpy.context.scene
    cam = scene.camera
    cam.data.lens = lens
    d = Vector((math.sin(yaw) * math.cos(pitch), math.cos(yaw) * math.cos(pitch), math.sin(pitch)))
    cam.location = Vector(target) + d * distance
    cam.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


def dressed(obj, parts):
    """Leaves only what everyone has and `parts`; see soldiers.py."""
    import bmesh

    color = obj.data.color_attributes["Shade"].data
    keep = [round(c.color[2] * 16) in (0, *parts) for c in color]
    b = bmesh.new()
    b.from_mesh(obj.data)
    b.verts.ensure_lookup_table()
    bmesh.ops.delete(b, geom=[v for v, k in zip(b.verts, keep) if not k], context="VERTS")
    b.to_mesh(obj.data)


def close(out, objects):
    """Heads and hands, everyone in other headgear."""
    out.mkdir(parents=True, exist_ok=True)
    color, surface = atlas.paint()
    images = image("color", color, True), image("surface", surface, False)
    mats = [material(c, *images) for c in CLANS]
    for o in objects.values():
        o.hide_render = True
    scene_setup()
    for name, gap, z, far, who in (
        ("ashigaru", 0.9, 1.45, 5.0, [("yari_ashigaru", (1,)), ("yari_ashigaru", (2, 7)), ("teppo_ashigaru", (3, 7)), ("yumi_ashigaru", (1, 8)), ("yari_ashigaru", (2, 8))]),
        ("samurai", 0.9, 1.5, 5.0, [("katana_samurai", (1,)), ("naginata_samurai", (2, 10)), ("yari_samurai", (3,)), ("katana_samurai", (4, 10)), ("yumi_samurai", (5,))]),
        ("monks", 0.9, 1.45, 5.0, [("naginata_monk", (11,)), ("naginata_monk", (2,)), ("yumi_monk", (11,)), ("yumi_monk", (2,)), ("teppo_samurai", (3,))]),
        ("riders", 2.2, 1.7, 11.0, [("general", ()), ("hatamoto", (1,)), ("hatamoto", (4,)), ("yari_cavalry", (3, 10)), ("katana_cavalry", (2,))]),
        ("face", 0.55, 1.48, 1.7, [("yari_ashigaru", (2, 7)), ("yari_ashigaru", (2,))]),
    ):
        made = []
        for i, (k, parts) in enumerate(who):
            o = posed(objects[k, 0], k, "guard" if name != "face" else "stand", 0.1, Vector(((i - (len(who) - 1) / 2) * gap, 0, 0)), mats[i % 2])
            dressed(o, parts)
            made.append(o)
        shot(out / f"{name}.png", (0, 0, z), far, 0.10, 0.45, (2000, 1000))
        if name == "riders":
            shot(out / "riders_back.png", (0, 0, z), far, 0.15, math.pi + 0.7, (2000, 1000))
        for o in made:
            bpy.data.objects.remove(o)


def scene_setup():
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.view_settings.view_transform = "AgX"
    scene.camera = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(scene.camera)
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.angle = 4, 0.02
    sun.rotation_euler = (math.radians(50), 0, math.radians(150))
    bpy.context.collection.objects.link(sun)
    world = bpy.data.worlds.new("sky")
    scene.world = world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.45, 0.55, 0.7, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.7
    bpy.ops.mesh.primitive_plane_add(size=80)
    ground = bpy.data.materials.new("ground")
    ground.diffuse_color = (0.12, 0.13, 0.06, 1)
    ground.use_nodes = True
    ground.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.12, 0.13, 0.06, 1)
    ground.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 1
    bpy.context.object.data.materials.append(ground)


def render(out, objects, only=None):
    """All pictures, or only the rows of poses named in `only`."""
    out.mkdir(parents=True, exist_ok=True)
    color, surface = atlas.paint()
    images = image("color", color, True), image("surface", surface, False)
    mats = [material(c, *images) for c in CLANS]
    for o in objects.values():
        o.hide_render = True
    scene_setup()

    def line(items, gap):
        made = [posed(objects[k, lod], k, c, t, Vector(((i - (len(items) - 1) / 2) * gap, 0, 0)), mats[side]) for i, (k, lod, c, t, side) in enumerate(items)]
        return made

    def clear(made):
        for o in made:
            bpy.data.objects.remove(o)

    foot = [m for m, (moves, _) in MODELS.items() if not moves.startswith("cav_")]
    horse = [m for m in MODELS if m not in foot]
    for name, models, gap, far in () if only else (("foot", foot, 1.1, 9.5), ("horse", horse, 2.4, 11)):
        made = line([(m, 0, "stand", 0.2, i % 2) for i, m in enumerate(models)], gap)
        shot(out / f"{name}_front.png", (0, 0, 1.2), far, 0.12, 0.5, (2000, 900))
        shot(out / f"{name}_back.png", (0, 0, 1.2), far, 0.2, math.pi + 0.6, (2000, 900))
        clear(made)
    for model in () if only else ("yari_samurai", "general", "naginata_monk"):
        made = line([(model, lod, "guard", 0.0, 1) for lod in range(4)], 1.2 if model in foot else 2.4)
        shot(out / f"levels_{model}.png", (0, 0.3, 1.0), 8 if model in foot else 12, 0.15, 0.6, (1800, 900))
        clear(made)
    seen = set()
    for model, (moves, _) in MODELS.items():
        if moves in seen:
            continue
        seen.add(moves)
        wide = moves.startswith("cav_")
        rows = {"move": [("walk", t) for t in (0, 0.25, 0.5)] + [("run", t) for t in (0, 0.25, 0.5, 0.75)], "act": [("attack", t) for t in (0, 0.28, 0.4, 0.5)] + [("hit", 0.3)], "death": [(c, t) for c in ("death_back", "death_front") for t in (0.26, 0.5, 1.0)],
                "death3": [(c, t) for c in ("death_flung", "death_spin", "death_slump") for t in (0.14, 0.36, 1.0)],
                "defend": [("parry", 0.45), ("parry_b", 0.45), ("dodge", 0.5)] + [("knockdown", t) for t in (0.14, 0.32, 0.62, 0.80)],
                "death2": [(c, t) for c in ("death_side", "death_knees") for t in (0.26, 0.55, 1.0)],
                "climb": [("climb", t) for t in (0.0, 0.25, 0.5, 0.75)] + [("haul", t) for t in (0.35, 0.68)] + [("fall", 0.2)],
                "act2": [(c, t) for c in ("attack_b", "attack_c") for t in (0.3, 0.5)] + [("parry", 0.4)],
                "sea": [(c, t) for c in ("row", "swim", "tumble") for t in (0.0, 0.25, 0.75)],
                "gaits": [(c, t) for c in ("trudge", "limp", "charge") for t in (0.0, 0.3, 0.6)],
                "blow": [(c, t) for c in ("attack", "attack_d") for t in (0.28, 0.42, 0.5, 0.64, 1.0)],
                "more": [("stand_b", 0.2), ("guard_b", 0.2), ("hit", 0.35), ("hit_b", 0.35), ("hit_c", 0.35), ("rebound", 0.62), ("rebound", 0.82)],
                "mood": [("rout", 0.1), ("rout", 0.45), ("cheer", 0.0), ("cheer", 0.25), ("fidget_a", 0.35), ("fidget_b", 0.3)]}
        if wide:
            for row in ("climb", "gaits", "blow", "more"):
                del rows[row]
            rows["unseated"] = [(c, t) for c in ("death_tipped", "death_toppled") for t in (0.15, 0.36, 0.54, 1.0)]
            rows["graze"] = [("graze", t) for t in (0.0, 0.25, 0.5, 0.75)]
            rows |= {c: [(c, t / 6) for t in range(6)] for c in ("walk", "trot", "canter", "run")}
        if moves.removeprefix("cav_") in ("yumi", "teppo"):
            rows["shoot"] = [("shoot", t) for t in (0.0, 0.45)] + [("reload", t) for t in (0.05, 0.22, 0.42, 0.63, 0.85)]
        for row, items in rows.items():
            if only and row not in only:
                continue
            made = line([(model, 0, c, t, i % 2) for i, (c, t) in enumerate(items)], (3.4 if "death" in row or row == "unseated" else 2.6) if wide else 1.8 if "death" in row else 1.6)
            shot(out / f"{row}_{moves}.png", (0, 0, 1.0), 27 if wide else 16, 0.35 if "death" in row else 0.10, 0.5 if "death" in row else 0.95, (2000, 800))
            clear(made)
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "soldiers.blend"))
