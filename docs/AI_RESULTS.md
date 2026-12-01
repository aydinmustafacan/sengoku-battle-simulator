# AI changes and measurements (2026-11-30)

## How the AI is measured

```sh
cargo run --release -p headless -- duel --a hard --b base:hard --seeds 100          # mirror
cargo run --release -p headless -- duel --a hard --b base:hard --seeds 60 --asym    # different armies
cargo run --release -p headless -- duel-trace --a hard --b easy --seed 3 --swap     # inspect one battle
AI_ABLATE=reserve,receive cargo run --release -p headless -- duel ...               # switch behaviours off
```

- **Mirror mode:** each seed gives one map and one army. Both AIs get the same
  army, and the battle is played twice with the deployment sides swapped.
- **`--asym` mode:** each seed gives two different armies. Each AI plays each
  army on each side, 4 battles per seed.
- **Score:** a win counts 1 and a draw 0.5. The ± figure is a 95% confidence
  interval.
- **Benchmark opponent:** `base:*` is `crates/ai_baseline`, a frozen copy of the
  AI from commit 583b82a.
- **How to read the numbers:** with 200 battles the interval is about ±7
  points. Differences smaller than that between two separate runs are noise.
  Comparisons on the **same seeds** (with and without a behaviour, via
  `AI_ABLATE`) are paired and more sensitive.

## What the battles showed

Tracing battles with `duel-trace` turned up problems that mattered more than
the ones first suspected:

1. **Battles that never ended.**
   - Seed 14: one army was down to its general and one horse-archer unit
     stuck at the map edge, so the battle ran to the 40-minute limit.
   - 9 to 11 of every 80 battles ended in a draw this way.
2. **Winning battles thrown away.** Seed 3: Hard had broken 9 of the enemy's
   13 units while losing 1 of its own. It then chased the routers across the
   field with exhausted infantry (fatigue 1.0) into the enemy's untouched
   archers, and lost.
3. **Forests were a minor issue.** Route-finding already costs forest at
   1.43× open ground. Infantry spent about 5% of its marching time in woods.

## Changes

| Change | Who | Effect (measured) |
|---|---|---|
| **Sim rule:** an army whose unbroken units hold under 10% of its soldiers has lost | both sides (sim) | Draws 11 → 1 per 80 battles; average battle 18 → 13 min |
| Exhausted infantry rests instead of pursuing; no running when tired | Normal, Hard | Largest single gain: Hard vs old Hard 50% → 59% (mirror, 80 battles) |
| Infantry doesn't chase cavalry or the general | Normal, Hard | Part of the line above |
| Retreats aimed at least 40 m inside the map | all | Fixes units stuck at the edge |
| Formation slots moved out of forest | Normal, Hard | Forest time about 5% → 3–4%; no measurable effect on wins |
| **Plan: Missile defence** (arrows shoot from behind the line) | Normal, Hard | As an opening plan it *lost* (47.8% of 46 battles). Now used only on first sight of an enemy with clearly fewer missiles: neutral to slightly positive |
| **Plan: Refuse a flank** (echelon against superior enemy horse) | Hard | Rarely triggers; no measurable effect |
| **Reserve counterattack:** 2 reserve units in large armies, swinging into the flank of enemies locked in melee | Hard | +2.5 points mirror, −1.9 asymmetric: neutral |
| **Timing:** when the enemy marches at us, stop and let them come | Hard | Same seeds: vs Easy 67.5% → 71.7%; vs old Hard 60.0% → 62.5% |

## Final numbers (all changes on)

| Match-up | Before (commit 583b82a) | After |
|---|---|---|
| Hard vs old Hard, mirror (200 battles) | 50% | **60.5% ± 6.8** |
| Hard vs old Hard, different armies (240 battles) | 50% | 50.8% ± 6.3 |
| Hard vs Easy, mirror (200 battles) | 61.9% ± 9.9 | 65.5% ± 6.5 |
| Normal vs Easy, mirror (200 battles) | 54.4% ± 10.2 | 65.5% ± 6.5 |
| Hard vs Normal, mirror (200 battles) | 48.8% ± 10.3 | 51.2% ± 6.9 |
| Easy vs old Easy (160 battles) | 50% | 51.2% ± 7.5 (Easy kept as it was) |
| Draws by time limit | ~12% | ~1% |

## Honest summary

- **Better than before:** with equal armies, the new Hard clearly beats the
  old Hard. Battles end decisively. Units no longer get stuck or chase
  hopelessly.
- **Not better with unequal armies:** army composition decides most of those
  battles, and the new behaviours don't change that.
- **The Hard/Easy gap has not widened:** about 65%, the same as before. Normal
  gained the most because it got the fatigue discipline, so Normal and Hard
  now play about equally. Hard-only features (bigger reserve, refused flank,
  timing) add little on top.

## Ideas for next time

- **Tune the numbers instead of adding rules.** Rest threshold, engage
  distance, the contact timer before engaging, reserve size and cavalry cycle
  timings are all hand-set. A black-box optimiser driven by `duel` (phase 0
  of `docs/RL_PLAN.md`) is the most promising way to widen the gap.
- **Separate the difficulties deliberately.** Either give Normal fewer of the
  Hard behaviours or make Easy's mistakes larger. That is a design choice for
  you: should Normal be weaker, or should Hard get stronger?
- **Composition-aware tactics** for unequal armies, for example archer-heavy
  armies kiting shock armies. This is where the asymmetric score could move.
