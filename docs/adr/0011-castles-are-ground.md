# 11. Castles are ground, and their pieces stand on it

Date: 2026-12-28. Status: accepted. Builds on [8](0008-works-are-a-layer-of-their-own.md).

## Context

Sieges need castles of several storeys, walls that men climb and fall from, gates, fire, and walls that
guns break. The simulation is one heightmap with one layer of soldiers on it. Floors above one another
would have needed a third coordinate in pathfinding, steering, melee, sight and both views.

## Decision

- **Open to the sky.** A castle is terraces, each a storey higher and further in, like the baileys of a
  real one. A storey is raised ground, so everything that works on ground works in a castle, and the
  player sees all of it at once. Nobody goes into a building; a tower gives better cover on the level of
  its bailey.
- **Pieces on top.** Each stretch of wall, gate, tower, barricade and the keep is a piece with hit points,
  fire and a state. Cells of the map know their piece, as they know their work (ADR 8). A map without a
  castle doesn't touch any of this, and its battles end in the same state as before, bit for bit.
- **The height of the ground never changes.** A breached wall can be walked up instead of climbed, but
  its slope is the same. So height, sight and caches stay valid, and replays need nothing new.
- **Many ways in.** Paths to a storey come from one flow field per goal, which prices gates, breaches,
  ladders and bare walls, instead of a search for each unit over a wall with thousands of equal ways up.
- **Orders name a piece.** `Command::Assault` says which; what a unit does there follows from what it is:
  guns bombard, archers shoot fire, others ram, hack or burn. Climbing is an ordinary march over a wall.
- **Winning.** The attacker must rout the garrison or hold the highest storey for 3 minutes. Counting
  the dead alone would reward a garrison that hides.
- **The attacker spends 60% more** before a castle, instead of 10%.

## Consequences

- With 60% more, Hard against Hard won 10 of 16 as attacker at Fushimi, 12 of 16 against the hill fort and
  5 of 16 against the great castle (`headless siege --battles 16 --a hard --b hard`). 16 battles give about
  ±25 points; this shows that both sides can win, not that it is even.
- Commands that measure the AI on the field leave castles out, so old numbers stay comparable.
- The player defends on the same maps turned round, north for south, since side 0 always deploys in the south.
- Floors under a roof remain impossible.
