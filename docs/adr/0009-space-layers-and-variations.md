# 9. Sound has space, layers and many variations

Date: 2026-12-28. Status: accepted. Builds on [7](0007-one-mixed-stream.md).

## Context

The mix of ADR 7 worked, but each weapon had a single recording, nobody screamed or shouted, every place
sounded like the same dry room, and the music changed by swapping whole loops.

## Decision

- **Variations.** A sound that is heard all the time has at least four recordings (a test holds it to that),
  and none is played twice in a row. `tools/audio/levels.py` measures loudness and sets the levels in the
  catalogue, which nobody has to guess any more.
- **One echo for all.** The mixer has a single reverb (`space.rs`), and each voice says how much it sends
  there. The place decides how the reverb answers: hardly on a plain, soon and dully in a wood, late and
  long in the mountains. The echo that ADR 7 thought might need another engine is 100 lines.
- **Distance is more than volume.** Volleys and charges have recordings of their own for afar, which fade in
  as the near ones fade out, and everything arrives with the speed of sound, after its smoke.
- **People.** A roar lies over each melee and grows with it; the dying, the charging, the rallied and the
  fleeing have voices. Cries are thinned out like blows: a few stand for many. They have budgets of their
  own, so that they never push out the weapons.
- **Music in layers.** Strings, drums, flute and zither of a piece start together, and the fighting decides
  how loud each is. Moods remain only where the harmony has to change (losing, the enemy in flight).
  While nothing happens, the music rests.
- **Only CC0 recordings.** The repository is public, and CC0 needs no conditions passed on. The originals
  stay out of it (`tools/audio/fetch_sources.py` gets them). Crowds are built from single shouts, so that
  no English can be made out.

The simulation still knows nothing of this. The one new message, a fence giving way, comes from the
renderer's side of the game.

## Consequences

- The budget grew from 50 to 78 voices. All of them with the reverb cost about 1.6% of a core (M1 Pro,
  release build). Silent layers cost next to nothing.
- The sounds take about 11 MB more in the repository, and more memory, since clips are kept decoded.
- The layers of a piece must have exactly the same length, or they drift apart; a test checks it.
