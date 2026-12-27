# Models made with Blender

`build.py` generates the soldiers and horses: ten models at four levels of
detail, their textures and their animation. `build_nature.py` does the trees,
bushes, reeds and rocks. Everything is code, so a change can be reviewed
like any other.

```sh
brew install --cask blender     # 5.3 or later
blender -b --factory-startup -P tools/blender/build.py                      # writes to assets/
blender -b --factory-startup -P tools/blender/build.py -- --preview /tmp/a  # and renders poses to /tmp/a
blender -b --factory-startup -P tools/blender/build_nature.py               # the same for plants
```

| File | What it holds |
|---|---|
| `skeleton.py` | names and resting places of the bones |
| `soldiers.py` | who there is and what he wears, for every level of detail |
| `horse.py` | the horse and its tack |
| `atlas.py` | paints their textures; the clan's colour is a mask, so both armies share them |
| `motion.py` | the clips, as functions of time; `mount` seats a standing pose on the horse |
| `shapes.py` | tubes, lofts, boxes and sheets that know their bones and texture |
| `nature.py`, `foliage.py` | plants and rocks, and their textures |
| `export.py` | writes the files |
| `preview.py` | the renders |

What the game expects of the files is described in
`crates/game_render/src/soldier_model.rs`. A vertex follows at most two bones:
they are packed in the second UV channel as `first + 64 * second`, and the
second one's share. The vertex colour's red is baked occlusion; green marks a
horse's hair, which the game colours. Plants are described in
`crates/game_render/src/nature.rs`.
