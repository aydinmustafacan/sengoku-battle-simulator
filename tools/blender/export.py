"""What the build scripts share: colour spaces and glTF export."""
from pathlib import Path

import bpy
import numpy as np

ASSETS = Path(__file__).resolve().parents[2] / "assets"


def linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def srgb(c):
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)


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
