# 8. Bridges, palisades and houses are a layer over the terrain

Date: 2026-12-28. Status: accepted.

## Context

The maps differed in hills, woods and rivers, but nothing on them was built by people. A bridge, a line of
stakes or a village gives a map an identity only if it matters to the battle. `TerrainKind` could have had
three more kinds, but the frozen AIs (`ai_baseline*`) match on it, and a cell under a bridge has two kinds:
the road men walk on and the river the water flows in.

## Decision

- `Terrain::works` says what is built on each cell: a bridge, a palisade or a house. It is empty on maps
  without any, and every rule about works starts by asking that, so those maps play to the last bit as before.
- Maps list `bridges`, `palisades` and `houses`. Works fill whole cells of 4 m; roads and water leave gaps in
  palisades.
- A **bridge** turns the water below it into road. `ground_kind` still tells the renderer about the river.
  `height_at` gives the deck, `vertex_h` the ground.
- Men on foot climb a **palisade** at a fifth of their speed, and defend themselves worse on it. Horses have to
  go round. Spears reach over it. It stops half of the low missiles, except those of a company right behind it.
- Nobody enters a **house**, and it blocks sight and missiles.
- Men who find a house or a palisade in their way look for the smallest turn that leads past it. Companies
  plan their way with the same A* as before, in which climbing costs as much as a detour of 40 m.
- `passable` is false for palisades, so that no AI, old or new, lines up on top of one.

## Consequences

- Five of the seven maps now have works, so battles on them end differently than before. Open Plains and Forest
  Hills have none, and their results are unchanged.
- The AI treats works as obstacles. It doesn't yet look for a palisade to stand behind.
- Works can't be destroyed, and houses can't be garrisoned.
