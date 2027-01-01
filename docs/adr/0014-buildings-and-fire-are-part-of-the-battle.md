# 14. Buildings and fire in a castle are part of the battle

Date: 2027-01-01. Status: accepted. Supersedes [13](0013-ruin-and-fire-are-for-the-eye.md). Builds on
[11](0011-castles-are-ground.md).

## Context

The houses in a castle were scenery. Soldiers walked through them, each player saw others burn, and a hall that
fell on a company hurt nobody (ADR 13). Fire harmed only men who stood on the burning piece itself. A
castle is a town of timber and straw: where it burns, and what stands in the way, should decide how it is stormed.

## Decision

- **Buildings are pieces of the castle**, like its gates and towers, with strength, fire and a state in the
  simulation. Maps list them (`buildings` in a castle), on the grid of 4 m. They stop men, sight and
  missiles. The renderer only shows what the simulation says; it decides nothing any more.
- **What they are made of counts.** Each kind has its own strength, height, and how easily it catches fire and how
  long it burns. Clay storehouses resist, stables go up like tinder, a powder store explodes.
- **Fire is a field of heat** on the grid, worked out anew every half second from what burns. Heat wounds men by
  how near they are, frightens and tires them further out. Men step back from it by themselves, unless they fight
  or were told to attack that building. Horses and guns don't go near it at all.
- **The wind** blows one way for a whole battle. It comes from the battle's seed, or from the map. Sparks fly
  further with it, and smoke drifts along it. Smoke blocks sight and takes the men's breath.
- **By night, fire gives away those near it.** Everyone sees a burning building, hidden enemies beside it or not.
  Fighting alone no longer lights houses: their smoke would tell of fights that nobody sees.
- **A burnt building warns before it falls.** It creaks for some seconds, and men who can, run. One that is shot to
  pieces falls almost at once. It kills when it reaches the ground, not when it starts to fall: about half of
  those right beside it who are still there, and it wounds or stuns the rest. Its ruin
  slows men, gives some cover, and is too hot to enter for a while.
- **The garrison may burn its own buildings**, by the same order as the enemy. It doesn't put out such a fire.
- **The strength of all this is in the `rules` of `units.ron`**, each 0 unless it is given. A replay carries its
  own rules and its own map, so old replays play as they did, to the last bit.
- **Blender makes a model for each state** of a building: whole, shot, burning, burnt out but standing,
  shot down, burnt down. What flies through the air while it falls is still cut from those at run time.

What stays from ADR 13: no physics engine, models cut on another thread before they are needed, dust shared
between buildings that fall together, a material of its own for fire in castles, and ruins that burn on.

## Consequences

- Nobody goes into a building, as before (ADR 11). Villages on field maps keep the rules of ADR 8: fire there is
  still for the eye.
- Battles in castles end differently than before, so older siege results can't be compared. `docs/AI_RESULTS.md` has
  both on the same seeds.
- An old replay of a siege shows its castle without the houses that used to be scenery.
- A new kind of building is a `Building` in `castle.rs`, and its six shapes in `tools/blender/castle_yard.py`.
