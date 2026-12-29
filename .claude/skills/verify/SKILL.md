---
name: verify
description: How to verify a change to this battle simulator before calling it done, committing or opening a PR. Use after changing any Rust code, shader or asset here, and before the first edit of a refactor (it needs a baseline). Covers what CI checks, the scripted play-tests that CI cannot run and must be run by hand, comparing end-state hashes, and measuring AI strength.
---

# Verifying a change

CI (`.github/workflows/ci.yml`) runs formatting, clippy, all tests, and a check
that the renderer doesn't depend on the AI. **It does not run the scripted
play-tests**: they need a window and a GPU. Green CI therefore says nothing
about input, the HUD, the menus or rendering. Run those by hand.

## What to run

| Changed | Run |
|---|---|
| Any Rust code | the CI checks |
| `game*` crates, shaders, `assets/` | + play-tests |
| `sim_core` | + play-tests + `replay-check` |
| `ai` | + play-tests + `duel` |
| `rules` in `units.ron` | + play-tests + `balance` + `exam` |
| Anything visible | + look at the screenshots |

## CI checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

CI runs the tests with `--profile ci`, which leaves Bevy unoptimised so that a
build without a cache is quick. Locally the dev profile saves a second build.

## Play-tests (by hand)

```sh
.claude/skills/verify/playtest.sh
```

Runs every script in `assets/scripts`, four at a time (`PLAYTEST_JOBS`); about
a minute, plus the build. They cover the controls (`smoke`), the menus
(`menu_flow`), the tutorial, morale (`rout_and_rally`), and AI battles on every
map, in each weather and time of day. It opens game windows, so it needs a
logged-in desktop. Pass script files to run only those. If it can't run (no
desktop, remote session), say in the PR that the play-tests were not run.

**Refactors must not change the end state.** Run it *before* editing and again
afterwards, and give both printed folders to

```sh
.claude/skills/verify/compare-playtests.sh BEFORE AFTER   # 0 same, 1 different, 2 can't tell
```

If you have already started, run it from a `git worktree` of the base commit.
Compare only runs from the same machine. When a behaviour change is intended, a new
hash is fine: say so in the PR.

A matching hash covers the simulation, not looks. For visible changes, open the
screenshots in the printed folder and compare them with the baseline's.
An all-black one means that other windows covered the game, not that rendering
is broken: run that script again with `PLAYTEST_JOBS=1`.

`tools/views.sh OUT` (land) and `tools/naval_views.sh OUT` (sea) take pictures
from fixed places, offscreen. Run them with a binary of the base commit as
`GAME`, too, and compare.

A failed check leaves a screenshot and a dump of every unit in that folder.
When adding a control or a screen, add steps for it to one of the scripts.

## Simulation and replays

```sh
cargo run --release -p headless -- replay-check
```

New battle state that affects the outcome must be reproduced by replays: put it
in the command log, or log it beside it as `StatReload` does.

## AI strength

```sh
cargo run --release -p headless -- exam --a hard --b v4:hard    # small situations, half a minute
cargo run --release -p headless -- duel --a hard --b v4:hard --seeds 20
```

The exam finds mistakes that duels hide; a skill should improve it. The duel
takes about a minute and uses every core, so don't time anything else
meanwhile. Run it before and after on the same seeds. 20 seeds (40 battles)
gives about ±15 points and only shows large changes; `--seeds 100` gives about
±7. Don't report a difference smaller than the interval as an improvement.
`v4:*`, `v3:*`, `v2:*` and `base:*` are the frozen `ai_baseline*` crates: never
edit them. For a final result use `--held-out` or `headless evaluate` (new maps,
army mixes, opponents and situations), but don't choose between versions with
them. `--rules original --attacker-more 50` plays by the balance up to v4.

## Reporting

State what was run and the result, including anything skipped and why.
