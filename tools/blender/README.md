# Models made with Blender

`build.py` generates the soldiers and horses: fifteen models at five levels of
detail, their textures and their animation. `build_nature.py` does the trees,
bushes, reeds, bamboo and rocks, and the farmhouses, walls, shrine, fences,
camps, castle and temple on and around the battlefield. Everything is code, so a change can be reviewed
like any other.

```sh
brew install --cask blender     # 5.3 or later
blender -b --factory-startup -P tools/blender/build.py                      # writes to assets/
blender -b --factory-startup -P tools/blender/build.py -- --preview /tmp/a  # and renders poses to /tmp/a
blender -b --factory-startup -P tools/blender/build.py -- --close /tmp/a    # or heads and hands
blender -b --factory-startup -P tools/blender/build.py -- --wiki            # only the wiki's pictures and textures, to assets/wiki
blender -b --factory-startup -P tools/blender/build.py -- --motion          # only the animation
blender -b --factory-startup -P tools/blender/build_nature.py               # the same for plants
blender -b --factory-startup -P tools/blender/build_castle.py               # and for castles and siege engines
blender -b --factory-startup -P tools/blender/build.py -- --motion          # only the soldiers' animation
```

| File | What it holds |
|---|---|
| `skeleton.py` | names and resting places of the bones |
| `soldiers.py` | who there is and what he wears, for every level of detail |
| `sculpt.py` | shapes blended from distance fields, meshed at any number of triangles, more of them where `keep` says so (a horse's head) |
| `man_body.py`, `horse_body.py` | heads, hands, feet and the horse, sculpted, and how their skin and coat are painted |
| `horse.py` | the horse's hair and its tack, richer for the general and his guard (`rank`); at the coarser levels `tuck` draws the skin in under them, so that it doesn't cut through |
| `atlas.py` | paints their textures; the clan's colour is a mask, so both armies share them |
| `motion.py` | the clips, as functions of time; `mount` seats a standing pose on the horse, `FALLS` says how it goes down in each death. The game times dust and turf to the hoofs: after changing `gait` or a fall, check `PUSHES` and `CRASH` in `soldier_model.rs` |
| `shapes.py` | tubes, lofts, boxes and sheets that know their bones and texture |
| `nature.py`, `foliage.py` | plants and rocks, and their textures. The trees' bark, twigs and leaves are CC0 scans, which `tools/textures/scans.py` downloads into `target/polyhaven` the first time |
| `buildings.py` | farms, shrine, camps, bridges, palisades, castle and temple; they share the plants' texture |
| `castle.py`, `build_castle.py` | walls, gates, towers, keeps, ladders and siege engines on the game's grid; their measures go to `assets/siege/pieces.ron`, which the simulation reads |
| `castle_yard.py` | what stands in the baileys: barracks, storehouse, stable, hall and powder store, which the map places, each in six states from whole to burnt down; braziers and stores, which `bailey.rs` in game_render places |
| `castle_wear.py` | holes that shot and fire leave in castles that still stand |
| `castle_ruin.py` | the bare frame that a fire leaves standing, and the wreck of what was shot down |
| `castle_paint.py` | the repeating textures of castles: fitted stones, tiles, storeys, plaster, planks and dressed stone, and the trim of roofs and gates in bands |
| `castle_roof.py` | roofs of castles: hollow slopes, ridges, gables, dolphins; also balconies and the long stones of corners |
| `portraits.py` | the pictures on the unit cards; the clan's colour is a mask here too |
| `wiki.py` | the pictures of the units in the wiki, and the textures of its 3D view; run it again when the soldiers change |
| `export.py` | writes the files |
| `preview.py` | the renders |

What the game expects of the files is described in
`crates/game_render/src/soldier_model.rs`. A vertex follows at most two bones:
they are packed in the second UV channel as `first + 64 * second`, and the
second one's share. The vertex colour's red is baked occlusion; green is 1 on
a horse's coat and a half on its mane and tail, which the game colours; alpha is how far wind and
stride move that hair, a man's skirts and other cloth that hangs, or the tassels of a horse's tack (`Shape.hang`), 0 where it is tied; blue is a sixteenth of the number of a part
that only some men wear (another helmet or crest, a cowl, a beard, a cape, a surcoat). `motion.py` holds 42 clips; their order is that of `Clip` in
`soldier_model.rs`. What only horses do (trot, canter, graze, look aside, shake the mane,
hang the head) takes the places of clips that riders never need, such as `climb` and `haul`
(`MOUNTED_CLIPS`). The hooves of neighbouring gaits are close together at every moment of the
stride (`GAIT_SHIFT`), as the game blends from one to the next. Riders share rows for what only men on foot do in
more than one way (`MOUNTED_SAME`). A blow lands halfway through its clip, and
the clip ends before the weapon is back: the game blends the rest of the way to
the guard. What the shader knows of each man (his clip, rank, what he wears, wounds, dust,
the slope he stands on) is a texel in `crates/game_render/src/roster.rs`. Plants and buildings are described in
`crates/game_render/src/nature.rs`.

A horse's texture is grey, for `coat_of` in `soldier_model.wesl` to dye: a dozen
coats from bay to palomino. Two of its channels mean something of their own. The
clan's share is how soon a place turns white, so one texture gives a star, a
blaze, a coronet or a stocking, by how much white `markings` lets a horse have.
Metal is where a bay is black: legs, muzzle, ears; at 1 it is hoof or eye, which
keep their colour. The previews show a bay; the unit cards and the wiki have
a horse of its own for each kind of cavalry (`HORSES` in `preview.py`; the wiki's 3D view reads its
colours from `assets/wiki/units.json`).

The parts of castles have metres in their first UV channel wherever
`castle_paint.py` has a texture for them, and that texture's layer in the second
one. Fitted stones are laid by where a wall stands in the world, so cells of the
same model don't look alike. See `crates/game_render/src/castle_material.rs`.
