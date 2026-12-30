"""What the wiki shows of the units: a picture of each on a transparent ground,
and what its 3D view needs besides the game's own models and animation."""
import json
import math

import bpy
import numpy as np
from mathutils import Vector

import atlas
from preview import CLANS, COATS, HORSES, dressed, image, material, posed, scene_setup, shot
from soldiers import ANTLERS, BEARD, CAP, COAT, COWL, CRESCENT, DISC, HAT, HEADBAND, HORNS, MODELS, TALL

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
    "ozutsu": ("teppo_ashigaru", ()),
    "mangonel": ("yumi_ashigaru", ()),
    "naginata_monk": ("naginata_monk", (COWL,)),
    "yumi_monk": ("yumi_monk", (HEADBAND,)),
    "teppo_samurai": ("teppo_samurai", (ANTLERS,)),
    "katana_cavalry": ("katana_cavalry", (HORNS,)),
    # The general leads the unit; the model called hatamoto is his bodyguard.
    "hatamoto": ("general", ()),
}


def web_textures(out, color, surface):
    """The atlas for browsers. Phones can't read the game's block compression,
    and a picture with alpha loses its colour where that is zero, so what the
    game packs in two textures of four channels are three of three here."""
    slope = surface[..., :2] * 2 - 1
    up = np.sqrt(np.clip(1 - (slope**2).sum(2), 0, 1)) * 0.5 + 0.5
    for name, pixels in {
        "color": color[..., :3],
        "normal": np.dstack([surface[..., :2], up]),
        # The clan's share, then roughness and metal where glTF has them.
        "surface": np.dstack([color[..., 3], surface[..., 2:]]),
    }.items():
        # Half the size of the game's.
        small = sum(pixels[y::2, x::2] for y in (0, 1) for x in (0, 1)) / 4
        h, w, _ = small.shape
        img = bpy.data.images.new(name, w, h, alpha=False)
        img.pixels.foreach_set(np.dstack([small, np.ones((h, w))])[::-1].astype(np.float32).ravel())
        img.file_format = "WEBP"
        img.save(filepath=str(out / f"soldiers_{name}.webp"), quality=90)
        bpy.data.images.remove(img)


def render(out, build, only=None):
    """Writes units/<unit>.webp to `out`, for all units or those named in `only`,
    and the files of the 3D view; `build` makes a model's object."""
    (out / "units").mkdir(parents=True, exist_ok=True)
    color, surface = atlas.paint()
    web_textures(out, color, surface)
    who = {unit: {"model": model, "wears": parts} | ({"coat": dict(zip(("body", "points", "mane", "white"), COATS[HORSES[model]]))} if model in HORSES else {}) for unit, (model, parts) in UNITS.items()}
    (out / "units.json").write_text(json.dumps(who, indent=2) + "\n")
    images = image("color", color, True), image("surface", surface, False)
    mats = {coat: material(CLANS[1], *images, coat) for coat in COATS}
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
        o = posed(base, model, "guard", 0.1, Vector((0, 0, 0)), mats[HORSES.get(model, "bay")])
        dressed(o, parts)
        # The same for all on foot and for all riders, to compare them by eye.
        # Those on foot are seen more from the front, or the longest spear would not fit.
        target, far, yaw = ((0, 0.35, 1.42), 9.6, 0.55) if MODELS[model][0].startswith("cav_") else ((0, 0.35, 1.17), 7.8, 0.35)
        shot(out / "units" / f"{unit}.webp", target, far, 0.06, yaw, (SIZE, SIZE), 100)
        bpy.data.objects.remove(o)
        bpy.data.objects.remove(base)
