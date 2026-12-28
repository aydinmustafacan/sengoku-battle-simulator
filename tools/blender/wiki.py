"""A picture of every unit for the wiki, on a transparent ground."""
import math

import bpy
from mathutils import Vector

import atlas
from preview import CLANS, dressed, image, material, posed, scene_setup, shot
from soldiers import ANTLERS, BEARD, CAP, COAT, CRESCENT, DISC, HAT, HORNS, MODELS, TALL

SIZE = 800
# By the unit's id in units.ron: the model, and what the man wears of the things
# that only some do.
UNITS = {
    "yari_ashigaru": ("yari_ashigaru", (HAT,)),
    "yumi_ashigaru": ("yumi_ashigaru", (HAT, BEARD)),
    "teppo_ashigaru": ("teppo_ashigaru", (CAP,)),
    "yari_samurai": ("yari_samurai", (DISC,)),
    "katana_samurai": ("katana_samurai", (HORNS,)),
    "naginata_samurai": ("naginata_samurai", (CRESCENT, COAT)),
    "yumi_samurai": ("yumi_samurai", (TALL,)),
    "yari_cavalry": ("yari_cavalry", (CRESCENT,)),
    "bow_cavalry": ("bow_cavalry", (ANTLERS,)),
    # The general leads the unit; the model called hatamoto is his bodyguard.
    "hatamoto": ("general", ()),
}


def render(out, build, only=None):
    """Writes <unit>.webp to `out`, for all units or those named in `only`;
    `build` makes a model's object."""
    out.mkdir(parents=True, exist_ok=True)
    color, surface = atlas.paint()
    mat = material(CLANS[1], image("color", color, True), image("surface", surface, False))
    scene_setup()
    scene = bpy.context.scene
    scene.render.film_transparent = True
    scene.view_settings.exposure = 1.1
    scene.render.image_settings.file_format = "WEBP"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.image_settings.quality = 85
    # From the side of the camera, so that the faces are lit.
    bpy.data.objects["sun"].rotation_euler = (math.radians(52), 0, math.radians(-140))
    bpy.data.objects["Plane"].hide_render = True
    for unit, (model, parts) in UNITS.items():
        if only and unit not in only:
            continue
        base = build(model)
        base.hide_render = True
        o = posed(base, model, "guard", 0.1, Vector((0, 0, 0)), mat)
        dressed(o, parts)
        # The same for all on foot and for all riders, to compare them by eye.
        # Those on foot are seen more from the front, or the longest spear would not fit.
        target, far, yaw = ((0, 0.35, 1.42), 9.6, 0.55) if MODELS[model][0].startswith("cav_") else ((0, 0.35, 1.17), 7.8, 0.35)
        shot(out / f"{unit}.webp", target, far, 0.06, yaw, (SIZE, SIZE), 100)
        bpy.data.objects.remove(o)
        bpy.data.objects.remove(base)
