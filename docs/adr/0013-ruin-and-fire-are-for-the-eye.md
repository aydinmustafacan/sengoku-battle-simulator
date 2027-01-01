# 13. Ruin and fire in a castle are for the eye only

Date: 2027-01-01. Status: superseded by [14](0014-buildings-and-fire-are-part-of-the-battle.md).

## Context

A castle's walls, gates and towers have strength and fire in the simulation (ADR 11), but little of that
showed. A tower that fell was swapped for a heap, its fire went out at once, every hit on a wall looked
the same wherever it landed, and the houses in the baileys couldn't be harmed at all.

## Decision

- **The renderer works out the ruin by itself**, from what the simulation already tells it. The only addition
  there is that an `EngineHit` event says which kind of engine it was, how high it struck and how fast. Events
  are not part of the state, so results, replays and hashes stay as they were.
- **The houses inside stay scenery.** They catch fire from hits, burning neighbours and fighting, and fall in,
  but they give no cover, block nobody and harm nobody. Fighting that the player can't see does them no harm
  on the screen, so that smoke doesn't betray it.
- **No physics engine.** A model is cut into pieces when it falls. Each piece hangs until its storey gives way,
  then flies on a parabola and comes to rest on the ground. With many about, buildings break into fewer and
  larger pieces, which also lie about for less time. The dust costs far more than the pieces (8 ms against
  0.5 ms for 3,400 of them), so buildings that fall at the same time share it.
- **Models are cut at run time, not in Blender.** The cuts need no files, and work for any building. They are made on another
  thread before a building falls.
- **Fire in castles has a material of its own.** The smoke shader is shared with the battles at sea and has no
  room for more kinds of particle.
- **Ruins burn on**: flames for about two and a half minutes, smoke for seven, less in rain.

## Consequences

- Two players, or a battle and its replay, may see a house burn in one and stand in the other. Nothing may be
  decided by it. If houses are to matter, they must move to the simulation and into replays.
- `--ablaze` and `--topple` start fires and collapses for pictures and measurements; `tools/perf.sh` has
  a burning castle by day and by night, and a falling one.
- A new kind of building in a castle needs damaged and ruined shapes in `tools/blender/castle_yard.py`.
