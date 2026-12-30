"""Pictures of every kind of soldier for the unit cards, five in a row in the
order of MODELS. The colours are those of a clan in black; the alpha channel
says where the clan's colour goes, and how brightly it is lit."""
import math
import tempfile
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

import atlas
from export import linear, srgb
from preview import HORSES, image, material, posed, scene_setup, shot
from soldiers import MODELS

# Bodyguards ride in the general's unit and have no card of their own.
MODELS = {k: v for k, v in MODELS.items() if k != "hatamoto"}

W, H, COLUMNS = 144, 176, 5


def pixels(path):
    img = bpy.data.images.load(str(path))
    out = np.array(img.pixels[:], np.float32).reshape(H, W, 4)[::-1]
    bpy.data.images.remove(img)
    return out


def render(path, objects):
    color, surface = atlas.paint()
    images = image("color", color, True), image("surface", surface, False)
    pairs = {coat: [material((v, v, v), *images, coat) for v in (0.0, 1.0)] for coat in {"bay", *HORSES.values()}}
    for o in objects.values():
        o.hide_render = True
    scene_setup()
    scene = bpy.context.scene
    # Black must stay black for the mask, so no film curve; no ground either.
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.exposure = 0.8
    scene.render.film_transparent = True
    # From the side of the camera, so that the faces are lit.
    bpy.data.objects["sun"].rotation_euler = (math.radians(52), 0, math.radians(-160 + 20))
    bpy.data.objects["Plane"].hide_render = True
    rows = math.ceil(len(MODELS) / COLUMNS)
    sheet = np.zeros((H * rows, W * COLUMNS, 4), np.float32)
    up = np.linspace(1, 0, H)[:, None, None]
    back = np.array([0.030, 0.022, 0.018]) * (1 - up) + np.array([0.115, 0.085, 0.055]) * up
    with tempfile.TemporaryDirectory() as tmp:
        for k, (model, (moves, _)) in enumerate(MODELS.items()):
            mounted = moves.startswith("cav_")
            shots = []
            for mat in pairs[HORSES.get(model, "bay")]:
                o = posed(objects[model, 0], model, "stand", 0.2, Vector((0, 0, 0)), mat)
                target, far = ((0, 0.40, 1.93), 4.7) if mounted else ((0.02, 0, 1.55), 2.25)
                shot(Path(tmp) / "p.png", target, far, 0.06, 0.62, (W, H), 100)
                shots.append(pixels(Path(tmp) / "p.png"))
                bpy.data.objects.remove(o)
            dark, light = (linear(s[..., :3]) for s in shots)
            alpha = shots[0][..., 3:]
            face = dark * alpha + back * (1 - alpha)
            mask = (light - dark).mean(-1, keepdims=True) * alpha
            y, x = k // COLUMNS * H, k % COLUMNS * W
            sheet[y : y + H, x : x + W] = np.dstack([srgb(np.clip(face, 0, 1)), np.clip(mask, 0, 1)])
    out = bpy.data.images.new("portraits", W * COLUMNS, H * rows, alpha=True)
    out.alpha_mode = "CHANNEL_PACKED"
    out.pixels.foreach_set(sheet[::-1].ravel())
    out.file_format, out.filepath_raw = "PNG", str(path)
    out.save()
