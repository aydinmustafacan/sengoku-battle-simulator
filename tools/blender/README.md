# Models made with Blender

`build.py` generates the ashigaru: his models at four levels of detail, his
textures and his animation. Everything is code, so a change can be reviewed
like any other.

```sh
brew install --cask blender     # 5.3 or later
blender -b --factory-startup -P tools/blender/build.py                      # writes to assets/
blender -b --factory-startup -P tools/blender/build.py -- --preview /tmp/a  # and renders poses to /tmp/a
```

| File | What it holds |
|---|---|
| `skeleton.py` | names and resting places of the bones |
| `ashigaru.py` | the shapes, for every level of detail |
| `atlas.py` | paints the textures; the clan's colour is a mask, so both armies share them |
| `motion.py` | the clips, as functions of time |
| `shapes.py` | tubes, lofts, boxes and sheets that know their bones and texture |
| `preview.py` | the renders |

What the game expects of the files is described in
`crates/game_render/src/soldier_model.rs`. A vertex follows at most two bones:
they are packed in the second UV channel as `first + 32 * second`, and the
second one's share.
