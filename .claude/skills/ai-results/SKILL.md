---
name: ai-results
description: Where the results of earlier AI tuning, duels and balance measurements are, which of them can still be compared, and how to keep new ones. Use before tuning or measuring the AI or the combat balance ("tune the AI", "is Hard better than Normal", "run CMA-ES"), before proposing an AI idea that may have been tried already, when asked about old results, and before deleting anything in target/ besides build output.
---

# Results of earlier AI measurements

## Where to look

1. `docs/AI_RESULTS.md`: conclusions, including what was tried and dropped. Search
   it before trying an idea.
2. `docs/ai_data`: the raw data behind its numbers.
3. `~/battle-sim-results/` on the maintainer's Mac: raw output that isn't in git. It
   may be missing on other machines; the conclusions don't depend on it.

| Folder there | What it is | Worth knowing |
|---|---|---|
| `tune-2026-12-25/` | A finished `headless tune` run: 40 generations, about 6 hours. `log.txt` has the scores, `params.txt` the numbers found, `state.ron` the state to resume from | **Not adopted**: +0.2 ± 6.2 on held-out battles |
| `duels-2026-11-30/` | Win rates between the difficulties and against `base:*` | From before attacker and defender existed |

## What can be compared

Battles changed on 2026-12-25 (attacker and defender), 2026-12-26 (combat balance) and
2026-12-27 (30 minutes instead of 20). Don't compare win rates across those dates:
measure both versions again on the same seeds. How to is in the `verify` skill.

## Tuning again

`headless tune` goes on from the `state.ron` in its `--out` folder. If that run has
already reached `--generations` (40 by default), it stops without tuning. Start a new
run with a new folder:

```sh
cargo run --release -p headless -- tune --out target/tune-<date>
```

## Keeping new results

- Write the conclusion in `docs/AI_RESULTS.md`, also when nothing was gained.
- Put the raw data behind a quoted number in `docs/ai_data`, with its command in the
  README there.
- Copy other output worth keeping from `target/` to `~/battle-sim-results/<what>-<date>/`.
  `cargo clean` deletes everything in `target/`.
