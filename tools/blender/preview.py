"""Renders the models in some poses, coloured as in the game."""
import math

import bpy
import numpy as np
from mathutils import Vector

import atlas
import motion
from ashigaru import WEAPONS

CLANS = [(0.62, 0.035, 0.025), (0.03, 0.07, 0.42)]


def image(name, pixels, srgb):
    img = bpy.data.images.new(name, atlas.SIZE, atlas.SIZE, alpha=True, float_buffer=False)
    img.colorspace_settings.name = "sRGB" if srgb else "Non-Color"
    img.alpha_mode = "CHANNEL_PACKED"
    img.pixels.foreach_set(np.asarray(pixels[::-1], np.float32).ravel())
    img.pack()
    return img


def material(clan, color, surface):
    mat = bpy.data.materials.new("clan")
    mat.use_nodes = True
    n, l = mat.node_tree.nodes, mat.node_tree.links
    bsdf = n["Principled BSDF"]
    c, s, shade = n.new("ShaderNodeTexImage"), n.new("ShaderNodeTexImage"), n.new("ShaderNodeVertexColor")
    c.image, s.image, shade.layer_name = color, surface, "Shade"
    tint = n.new("ShaderNodeMix")
    tint.data_type, tint.blend_type = "RGBA", "MULTIPLY"
    tint.inputs["B"].default_value = (*clan, 1)
    l.new(c.outputs["Alpha"], tint.inputs["Factor"])
    l.new(c.outputs["Color"], tint.inputs["A"])
    dark = n.new("ShaderNodeMix")
    dark.data_type, dark.blend_type = "RGBA", "MULTIPLY"
    dark.inputs["Factor"].default_value = 1
    l.new(tint.outputs["Result"], dark.inputs["A"])
    l.new(shade.outputs["Color"], dark.inputs["B"])
    l.new(dark.outputs["Result"], bsdf.inputs["Base Color"])
    sep = n.new("ShaderNodeSeparateColor")
    l.new(s.outputs["Color"], sep.inputs["Color"])
    l.new(sep.outputs["Blue"], bsdf.inputs["Roughness"])
    l.new(s.outputs["Alpha"], bsdf.inputs["Metallic"])
    return mat


def posed(obj, kind, clip, t, at, mat):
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


def render(out, objects):
    out.mkdir(parents=True, exist_ok=True)
    color, surface = atlas.paint()
    images = image("color", color, True), image("surface", surface, False)
    mats = [material(c, *images) for c in CLANS]
    for o in objects.values():
        o.hide_render = True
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

    def line(items, gap):
        made = [posed(objects[k, lod], k, c, t, Vector(((i - (len(items) - 1) / 2) * gap, 0, 0)), mats[side]) for i, (k, lod, c, t, side) in enumerate(items)]
        return made

    def clear(made):
        for o in made:
            bpy.data.objects.remove(o)

    made = line([("yari", 0, "stand", 0.2, 0), ("yumi", 0, "stand", 0.2, 1), ("teppo", 0, "stand", 0.2, 0)], 1.1)
    shot(out / "front.png", (0, 0, 1.15), 5.2, 0.12, 0.35, (1500, 1100))
    shot(out / "back.png", (0, 0, 1.15), 5.2, 0.2, math.pi + 0.5, (1500, 1100))
    clear(made)
    made = line([("yari", lod, "guard", 0.0, 1) for lod in range(4)], 1.2)
    shot(out / "levels.png", (0, 0.3, 1.0), 6.5, 0.15, 0.6, (1500, 900))
    clear(made)
    for kind in WEAPONS:
        items = []
        for clip, times in (("walk", (0, 0.25, 0.5)), ("run", (0, 0.25, 0.5)), ("attack", (0.28, 0.5)), ("hit", (0.3,))):
            items += [(kind, 0, clip, t, 0) for t in times]
        made = line(items, 1.5)
        shot(out / f"move_{kind}.png", (0, 0, 0.9), 16, 0.08, 1.15, (2000, 800))
        clear(made)
        items = [(kind, 0, c, t, 1) for c, times in (("shoot", (0.0, 0.1, 0.45)), ("reload", (0.05, 0.22, 0.42, 0.63, 0.85)))for t in times] if kind != "yari" else []
        items = items or [(kind, 0, "attack", t, 1) for t in (0, 0.15, 0.28, 0.4, 0.5, 0.7, 0.85)]
        made = line(items, 1.5)
        shot(out / f"act_{kind}.png", (0, 0, 0.9), 16, 0.08, 1.15, (2000, 800))
        clear(made)
        items = [(kind, 0, c, t, 0) for c in ("death_back", "death_front") for t in (0.26, 0.5, 1.0)]
        made = line(items, 2.0)
        shot(out / f"death_{kind}.png", (0, 0, 0.6), 16, 0.35, 0.5, (2000, 800))
        clear(made)
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "ashigaru.blend"))
