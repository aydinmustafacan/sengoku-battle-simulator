# 12. What sets a unit apart is a field in its definition

Date: 2026-12-28. Status: accepted.

## Context

Warrior monks should differ from samurai by more than numbers: they stand when others run, and those beside
them take heart. Matchlock samurai and katana cavalry needed models and pictures of their own, but those were
chosen by a unit's class, which they share with older units.

## Decision

- **Traits are optional fields in `units.ron`** (`fearless`, `inspires`), not a new unit class and not a
  check for a unit's name. A unit that leaves them out has none. Replays carry their own units file, so old
  ones play as before.
- **They always work.** There is no button to press, so the AI needs no new skill to use them. Its forecasts
  count them.
- **Inspiration doesn't add up.** Only the strongest inspiring friend within 50 m counts, so a line of monks
  is worth no more to its neighbours than one unit of them. Units in flight inspire nobody.
- **Models and portraits go by the unit's id**, and fall back on its class. A unit that is only written into
  `units.ron` still has a body.
- **The new models reuse the motions of the old ones.** The animation texture has a row for each frame
  and is not far from the size that every graphics card supports.

## Consequences

- Another trait is a field, its effect in one system, a line in `UnitDef::traits` for the game's panels, and
  one in the wiki's `traitsOf`.
- Computer-made armies may now contain the new units, so the same seed gives another army than before.
- The frozen `ai_baseline*` crates know nothing of the traits and are left that way.
