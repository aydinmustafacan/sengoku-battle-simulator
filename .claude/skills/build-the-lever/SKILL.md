---
name: build-the-lever
description: Decide whether a change to this battle simulator should be made or proved by a tool (codemod, comparison script, test, headless subcommand) instead of by hand, build the smallest one, and prove the tool itself with seeded controls. Use when a task repeats one pattern across crates or data files ("rename every", "change this in all maps/scenarios/scripts", "move all X to Y"), when correctness cannot be seen in the diff ("prove nothing changed", "same battles as before", "is the wiki in step with the code", "did the AI get better"), before writing a new script or headless subcommand, before fanning work out to subagents, and before claiming that a bulk change or a comparison is complete. Not for ordinary features and fixes, whose proof is a test plus the verify skill, nor for one or two obvious edits.
---

# Build the lever

When a change repeats a pattern, or its correctness cannot be seen by reading
the diff, make or prove it with a tool instead of by hand. The tool is what a
reviewer reruns instead of trusting you.

`verify` says which existing checks to run for a change. This skill is for
when those don't cover the claim, or when the edit itself should be scripted.

## When

| The work | The lever |
|---|---|
| The same edit in many places | A codemod: see [Bulk edits](#bulk-edits) |
| "Nothing changed" | State hashes before and after: see [Comparisons](#comparisons) |
| "The AI / the balance got better" | An existing `headless` subcommand, with its interval |
| Two files must agree (Rust and wiki, Rust and RON, code and art) | A test that reads both |
| A rule that must keep holding | A test in the crate, or a CI step |
| Models, textures, animation | The generators in `tools/`; never edit their output |
| A feature or a fix | A test. No extra script. |
| One or two obvious edits | Your hands. Stop reading here. |

**Cost rule.** If building the tool takes longer than the work by hand, the
work won't recur, and the diff can be checked by reading, do it by hand.

## Bulk edits

1. **Do the first one by hand.** It shows what the edit really is.
2. **Script it, and run it on that one.** It must give the same diff.
3. **Count the places first** (`rg -c`), and compare with `git diff --stat`
   afterwards. A mismatch is a finding.
4. **A second run must change nothing.**
5. **Then `verify`.** The tool says what changed; the build, the tests and the
   hashes say whether it is right. The diff is still reviewed.

For Rust symbols, change the definition and let the compiler list the places:
`cargo check --workspace --all-targets --message-format short`. Also check the
ship build (`-p game --no-default-features`), which compiles different code.

What the compiler does **not** see here:

- **Names in data.** Unit ids such as `yari_ashigaru` are strings in Rust, in
  `assets/**/*.ron`, `crates/headless/maps` and the wiki.
- **RON fields.** Only the combat rules and input scripts reject unknown
  fields. A map or scenario field that was renamed in Rust but not in the file
  is ignored, and its `#[serde(default)]` used instead: no error, another
  battle.
- **Old replays**, which hold a copy of `units.ron` and the setup. Keep old
  names readable, e.g. with `#[serde(alias = "...")]`.
- **WESL shaders**, and the wiki's tests, which search the Rust source for
  exact text.

Leave these out of every codemod:

- `crates/ai_baseline*`: frozen opponents. A workspace-wide `sed` or
  `cargo fix` hits them too. If a change of `sim_core`'s API forces an edit,
  make only that one and prove that they play the same battles (below).
- `docs/ai_data`: measurements, kept as they were taken.
- `crates/*/src/evaluator.txt`, `assets/models`, `assets/textures`: generated.

## Comparisons

The simulation is deterministic, so "nothing changed" can be proved: same
seed, same hash. Compare builds on the same machine only.

| Claim | Hashes to compare |
|---|---|
| The game plays the same | Two runs of `.claude/skills/verify/playtest.sh`, by `compare-playtests.sh` next to it |
| The AI plays the same | `headless duel --a hard --b v4:hard --seeds 10 --list` |
| The frozen AIs play the same | the same with `--a v4:hard --b v3:hard`, and so on |
| A replay reproduces its battle | `headless replay-check`: one battle a run, so try several `--seed`s |

Take the baseline *before* editing, or from a `git worktree` of the base
commit. Compare only the parts that must be equal. Timings differ from run to
run: keep only the `^seed` lines of a duel.

Win rates are not hashes. A difference smaller than the interval is not a
result: see `verify`.

### Prove the tool

A comparison that has never seen a mismatch has not been shown to detect one.

- **Break each thing it compares once**, and watch it fail. For hashes, change
  one number in `units.ron`; for a test that reads two files, change either.
- **Missing input is "inconclusive", never "match".** Two empty outputs are
  equal. Check that there are as many lines as battles or scripts. A script
  that printed no end state was not compared.
- **Exit codes:** 0 match, 1 mismatch, 2 inconclusive.

`headless` uses the same codes: 2 for arguments it doesn't understand, or an
`--only` that matches nothing. A new subcommand or flag goes in the table in
`crates/headless/src/cli.rs`, and into the README, which a test checks.

## Where the tool lives

| The tool | Where |
|---|---|
| A one-off codemod or proof | The scratchpad. Its command and result go in the PR. |
| A measurement of battles or the AI | A `headless` subcommand, listed at the top of its `main.rs` and in the README |
| Something only the running game can show | An input script in `assets/scripts`; `playtest.sh` picks it up |
| Frame times | A table of `--render-bench`, run by `tools/perf.sh` |
| A rule that must never regress | A test in the crate it is about |
| A check that will be run again and fits none of these | Next to the skill that owns it |

Smallest thing that does the job: no options nobody uses. Don't commit a
one-off codemod. Keep the raw output behind a number quoted in
`docs/AI_RESULTS.md` in `docs/ai_data`, with its command in the README there.

A new tool should finish in about a minute, or say in its help how long it
takes. `headless` and the play-tests use many cores: don't run them beside
anything that measures time.

## Fanning out

A script beats subagents. Use them only when the user asks for them and each
piece needs judgement. Then write the standard down once, point all of them at
it, and let them report while this session edits. They must not build in the
same `target/` at once (they would wait for each other) or run duels side by
side.

## Levers that already exist

Reuse or extend these before writing a new one:

- `.claude/skills/verify/playtest.sh`: every input script, with end-state
  hashes; `compare-playtests.sh`: whether two such runs ended alike
- `headless`: `duel`, `exam`, `evaluate`, `balance`, `matchup`, `lab`,
  `anatomy`, `regret`, `fights`, `replay-check`, `bench`; the README says what
  each one answers
- `tools/perf.sh`: fails if 8,000 soldiers take longer than 16.6 ms a frame
- `tools/blender/build.py`, `tools/textures/build_ground.py`: the art, from code
- `crates/game_render/tests/assets.rs`: sizes, formats and triangle budgets of
  the art
- `same_orders` in `crates/headless/src/duel.rs`: whether two versions of the
  AI give the same orders. `v4_is_the_hard_of_today` is meant to end when Hard
  learns something new; `easy_and_normal_play_as_before` is not.
- `wiki/src/game/*.test.ts`: the wiki's numbers and texts against the Rust source
- the last step of CI's `test` job: the renderers must not depend on the AI
