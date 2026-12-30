# Sengoku Battle Simulator

Battles on land and at sea, in Rust with Bevy. `README.md` has every command and
the project layout, `docs/adr` the reasons behind the design. Read the ADR about
an area before changing how it works.

## Commands

```sh
cargo dev -- --quick --3d                                 # run the game, quick to rebuild
cargo test -p sim_core                                    # tests of one crate
cargo fmt --all -- --check                                # what CI checks:
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p game --no-default-features -- -D warnings   # ship build, compiles other code
cargo test --locked --workspace
cd wiki && pnpm lint && pnpm test && pnpm build           # needs VOLTA_FEATURE_PNPM=1
```

CI doesn't run the play-tests. The `verify` skill says what to run for which
change: use it before calling a code change done.

## Rules that are easy to break

**Crate boundaries** (CI checks most of them)
- `sim_*`, `naval_core`, the AI crates and `headless` don't depend on Bevy.
- `game_core`, the renderers and the audio crates don't depend on the AI.
- Land and sea don't know each other. What both need goes in `sim_base`.
- The simulation doesn't know about graphics or sound. What is only for the eye
  or ear lives in the render and audio crates and never changes a battle.

**Determinism**
- The same seed and commands must give the same state hash. In the simulations,
  take randomness only from the battle's seeded generator, and never use the
  clock or the order of a `HashMap`.
- State that affects the outcome must be reproduced by replays (`replay-check`).
- Old replays must still load: they carry their own copy of `units.ron`. Give new
  fields a `#[serde(default)]` that keeps the old behaviour, and renamed ones an
  `alias`.

**AI**
- It gives the same `Command`s as a player and sees only what its units see. Don't
  let the screen, the sound or the AI give away what fog of war hides.
- Never edit `crates/ai_baseline*`: they are frozen opponents to measure against.
- Claim that the AI or the balance got better only with a measurement and its
  interval. The `ai-results` skill says what has been tried and where the numbers are.

**Data and generated files**
- Balance and unit stats belong in `assets/data/units.ron`, ships in
  `assets/naval/ships.ron`. What sets a unit apart is a field there, not a check
  for its name.
- A misspelt field in a map or scenario is ignored without an error.
- `assets/models`, `assets/textures` and most of `assets/audio` are generated:
  change the scripts in `tools/`, not their output. A test limits the size of `assets/`.
- The wiki repeats the combat, morale, fatigue and terrain rules in
  `wiki/src/game/mechanics.ts`. After changing those in Rust, run `pnpm test` there.

**Performance**
- 8,000 soldiers must draw within 16.6 ms a frame (`tools/perf.sh`, on an M1 Pro).
  Run nothing else while measuring.

## Keep in step

- A new `headless` subcommand or flag: the table in `crates/headless/src/cli.rs` and the README.
- A new control or screen: a step in a script in `assets/scripts`.
- A decision that shapes the game or its code: a new ADR, listed in `docs/adr/README.md`.
  Mark the old one as superseded, don't rewrite it.

## `target/` holds more than build output

Don't run a plain `cargo clean`: `headless tune` and the play-tests write their
results to `target/tune` and `target/script-runs`. To free space, delete only
`target/debug`.

## Commits and pull requests

- Work on a branch and open a PR to `main`.
- The title is a plain sentence about what changed for the player or developer, without
  a prefix such as `feat:`. The body says why, with numbers where there are any.
- The PR says what was checked and how, and what was not.
