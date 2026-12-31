# Where the assets come from

Everything in this folder is made for this project (MIT, like the code), except:

| Files | Source | Licence |
|---|---|---|
| `textures/ground_*.ktx2` | [Poly Haven](https://polyhaven.com): [leafy_grass](https://polyhaven.com/a/leafy_grass), [forrest_ground_01](https://polyhaven.com/a/forrest_ground_01), [dirt_floor](https://polyhaven.com/a/dirt_floor), [brown_mud_02](https://polyhaven.com/a/brown_mud_02), [forest_leaves_02](https://polyhaven.com/a/forest_leaves_02), [rocks_ground_02](https://polyhaven.com/a/rocks_ground_02); recoloured and packed by `tools/textures/build_ground.py` | CC0 |
| bark, twigs and leaves of the trees and ferns in `textures/foliage.ktx2` and `textures/foliage_normal.ktx2` | [Poly Haven](https://polyhaven.com): [japanese_cedar_bark](https://polyhaven.com/a/japanese_cedar_bark), [pine_bark](https://polyhaven.com/a/pine_bark), [jolcham_oak_bark_01](https://polyhaven.com/a/jolcham_oak_bark_01), [fir_tree_01](https://polyhaven.com/a/fir_tree_01), [pine_tree_01](https://polyhaven.com/a/pine_tree_01), [island_tree_01](https://polyhaven.com/a/island_tree_01), [fern_02](https://polyhaven.com/a/fern_02); cut out, recoloured and laid out by `tools/blender/foliage.py`, which paints the rest | CC0 |
| `fonts/ZenAntique-subset.ttf` | [Zen Antique](https://github.com/googlefonts/zen-antique), copyright 2021 The Zen Antique Project Authors; cut down to Latin letters and 戦国 with fontTools | [SIL OFL 1.1](fonts/OFL.txt) |
| `audio/voices/*` | Spoken by [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) (Apache 2.0) through `tools/audio/build_voices.py`, with the voice `jm_kumo` blended with others. That voice was trained on a reading of [蜘蛛の糸](https://github.com/koniwa/koniwa/blob/master/source/tnc/tnc__kumonoito.txt) by TV Nishinippon (TNC), from the Koniwa corpus | recording: [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| `audio/crowd/*`, `audio/detail/*`, most of `audio/combat/*` and some of `audio/movement/*` (see `audio/README.md`) | Cut and layered by `tools/audio/build_battle.py` from the [Red](https://archive.org/details/Red_Library_Weapons_Swords) and [SSE](https://archive.org/details/SSE_Library_WEAPONS) libraries (University of Southern California, published by Craig Smith) and [The Designer's Choice](https://archive.org/details/designers-choice-complete) (Nicholas A. Judy); `tools/audio/sources.py` lists every recording | CC0 |
| `audio/music/*` | Composed for this project (`tools/audio/build_music.py`), played on samples from [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) and the [Versilian Community Sample Library](https://github.com/sgossner/VCSL) | samples: CC0 |

This repository is public, so a file whose licence forbids passing it on must not
be committed. Put such files in `assets/local/`, which git ignores; the game has to
run without them.
