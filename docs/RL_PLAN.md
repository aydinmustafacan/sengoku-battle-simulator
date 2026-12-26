# Plan: training the battle AI with reinforcement learning

Status: phase 0 is done (2026-12-25), the rest is only a plan (written 2026-11-30).

## 1. Goal

Train a commander that controls one army against the scripted AI and, later,
against copies of itself. Success means beating the current scripted Hard AI
in fair matches (same army, both deployment sides), measured with
`headless duel`. The trained policy should also run inside the game as a
selectable opponent.

## 2. Why this project suits RL, and what makes it hard

**What helps:**
- The simulation (`sim_core`) is pure Rust, has no engine dependency, and is
  deterministic: same seed and same commands give the same battle. Results can
  be reproduced exactly and replays work.
- It is fast. Measured on an M1 Pro (10 cores), full AI-vs-AI battles of about
  1,500 soldiers per side run at roughly 11,000 sim ticks per second across
  the machine, including both scripted AIs.
- The AI already talks to the battle only through `Command`s and a
  fog-of-war-filtered `SideView`. A learned policy plugs in at exactly the
  same point, so it can't cheat in ways the scripted AI can't.
- There is a fair evaluation harness: `headless duel`, with mirror and
  asymmetric modes, swapped sides and confidence intervals. There is also a
  frozen baseline opponent (`ai_baseline`).

**What makes it hard:**
- **Long episodes.** A battle lasts 10 to 20 minutes, which is 600 to 1,000
  decisions if the policy acts every second. The win/loss reward only arrives
  at the end.
- **Large, variable action space.** There are up to 20 units, each able to move
  anywhere or attack any enemy, and the number of units changes as they die
  or rout.
- **Partial observability.** Fog of war: the policy sees only what its units
  see.
- **Non-stationary opponents** in self-play.

## 3. Design

### 3.1 Where the policy sits: a "commander" interface

Introduce a trait in the `ai` crate:

```rust
pub trait Commander {
    fn deploy(&mut self, b: &mut Battle);
    fn think(&mut self, b: &Battle) -> Vec<Command>;
}
```

The scripted `AiCommander`, `ai_baseline` and the learned policy all implement
it. `headless duel` and the game then treat them the same way;
`duel::Commander` already does this as an enum.

### 3.2 Action space: per-unit intents, not raw coordinates

Raw per-unit targets anywhere on the map are too hard to learn. Instead, every
decision step (every 20 ticks = 1 s), the policy chooses one **intent** per
own unit from a small discrete set. A deterministic **action decoder** in Rust
turns intents into `Command`s:

| Intent | Decoded as |
|---|---|
| Hold / rest | `Halt` (or keep the current order) |
| Advance | `Move` 40 m toward the enemy centre, keeping formation |
| Fall back | `Move` 40 m back, kept inside the map |
| Attack *k* | `Attack` the k-th of the K nearest visible enemies (K = 6), walking |
| Charge *k* | the same, running |
| Flank left / right | `Move` to a point beside or behind the nearest engaged enemy |
| Toggle fire at will | `FireAtWill` (missile units only) |
| Rally | `Rally` (general only, when ready) |

An **action mask** removes impossible choices: dead or routing units, targets
that aren't visible, fire controls on melee units, Rally on cooldown. This is
"multi-discrete with masking". PPO handles it well.

Two design checks:
- The scripted AI's decisions can be expressed in this action space. That
  enables behaviour cloning (phase 3), and it proves the space is expressive
  enough. Test: the scripted AI routed through encoder and decoder should
  score close to the original in `duel`.
- Formation placement (line slots, missiles in front) stays in the decoder,
  where hand-written geometry is reliable. The policy decides *what* to do,
  not *where every soldier stands*.

### 3.3 Observation: a set of entities plus a small map

Everything is built from `SideView`, so fog of war is respected:

- **Own units** (up to 21): class (one-hot), position relative to the army
  centre and rotated so "forward" is toward the enemy, facing, soldiers alive
  (fraction), morale, morale state, fatigue, ammunition fraction, in melee,
  flanked, braced, current intent.
- **Enemy units** (up to 21): class, relative position, facing, soldiers,
  visible-now or last-seen, routing, in melee, braced.
- **Global:** battle time, own and enemy strength (fractions), weather and time
  of day, plus a downsampled 32×32 terrain grid around the armies (height,
  forest, water, rough ground). A unit's own surroundings come from
  sampling this grid at its position.

Entities are fed to a permutation-invariant network, so the unit count can vary.

### 3.4 Network

A small transformer over entity embeddings (2 to 3 attention layers, width
about 128), plus a convolutional encoder for the terrain grid:
- **Per-unit intent head:** each own-unit token gives logits over intents.
- **Pointer head for targets:** dot products between own-unit and enemy tokens
  pick the target *k*.
- **Value head** for PPO.
- **Memory, optional:** an LSTM or GRU over time. Start without one; last-seen
  enemy positions already give some memory.

### 3.5 Reward

- **Terminal:** +1 for a win, −1 for a loss, 0 for a draw.
- **Shaping, only to get learning started:** per step, the change in
  (enemy soldiers lost − own soldiers lost) / initial soldiers, plus a small
  bonus when an enemy unit routs. Scale it so a whole battle's shaping adds up
  to about ±0.5.
- **Time:** a small penalty per step against stalling. The
  remnant-army rule in `check_end` already ends most stalemates.
- **Anneal the shaping toward zero** once the policy wins reliably, so the
  final behaviour optimises for winning, not kill counts.

**Watch for reward hacking:** units hiding at the map edge to avoid losses,
farming kills on routers while losing the battle, or never engaging. The duel
win rate is the measure that matters, not the reward curve.

### 3.6 Training stack

- **Environment in Rust**, in a new crate `rl_env`. It holds the observation
  encoder, action decoder and masks, and owns N battles that it steps in
  parallel with rayon (a vectorised environment). It is pure Rust, so it can be
  tested and benchmarked without Python.
- **Python bindings** via PyO3 + maturin (`sengoku_env`), exposing a
  Gymnasium-style vector API:
  `reset(seeds, maps, armies, opponents) -> obs, masks` and
  `step(actions) -> obs, rewards, dones, infos`.
  One Python call steps the whole batch, so Python overhead stays small.
- **Learner:** PyTorch with a CleanRL-style PPO, adapted for action masks and
  entity inputs. Ready-made libraries such as Stable-Baselines3 don't handle
  entity inputs or pointer heads well. RLlib could, but adds a lot of weight.
- **Deployment in the game:** export the policy to ONNX and run it in Rust with
  `tract` (pure Rust, no native libraries) inside a `LearnedCommander`.
  Inference happens once per second for about 40 tokens. It should cost well
  under a millisecond, but this needs to be measured.

### 3.7 Rough compute budget (estimate, to be checked in phase 1)

- About 11,000 sim ticks per second on an M1 Pro, at one decision per 20 ticks,
  gives about 550 decision steps per second for one controlled side, before
  network inference. That is roughly 2 million steps per hour.
- PPO on a problem this size typically needs 10 to 100 million steps: an
  overnight run up to a few days on this machine.
- Smaller battles (4 to 8 units a side) run several times faster and are where
  learning should start (see the curriculum below).
- If that's too slow:
  - decide every 2 s instead of 1 s;
  - use smaller battles for longer;
  - rent a many-core CPU machine. The sim is CPU-bound and scales with cores;
    a GPU only helps the network.

## 4. Phases

Each phase ends with a measurable check. Don't start the next phase until it
passes.

**Phase 0: cheap wins without neural networks.** *Done 2026-12-25; the check
failed.* `AiParams` and `headless tune` (CMA-ES) exist. A night of tuning gained
+0.2 ± 6.2 points on battles it hadn't seen, so the numbers stayed as they were
([AI_RESULTS.md](AI_RESULTS.md)). What it teaches for the next phases: the scripted
AI's numbers hardly matter, so a policy has to win by different *behaviour*; and
check it on `duel --held-out`, because scores on training battles flatter.
The scripted AI has many hand-set numbers: rest threshold, engage distance,
missile-contact time, reserve size, cavalry charge cycle. Expose them as
`AiParams`, then tune them with a black-box optimiser such as CMA-ES or
Bayesian optimisation, using `headless duel` win rate as the objective.
- This is "learning" with no network. It improves the shipped AI right away
  and teaches which numbers matter.
- Check: the tuned Hard beats the hand-tuned Hard in duels (mirror and
  asymmetric), with the confidence interval above 50%.

**Phase 1: the environment.**
- Write `rl_env` (encoder, decoder, masks, vectorised stepping) and the PyO3
  bindings.
- Measure environment steps per second.
- Run a random policy as a sanity check (it should lose almost always).
- Run the scripted AI through the action space (it should score close to the
  real scripted AI).
- Check: the env reaches at least 300 decision steps per second per core on
  small battles, and the scripted-through-env version scores within 10 points
  of the original against `base:hard`.

**Phase 2: small battles and a first PPO.**
- 4 to 6 units a side on Open Plains, opponent Easy, then Normal.
- Check: over 70% against Easy and over 50% against Normal on small battles.

**Phase 3: behaviour cloning to bootstrap full battles.**
- Record (observation, intent) pairs from the scripted Hard AI in full battles.
  This works because its decisions are expressible in the action space.
- Train the network to imitate them, then fine-tune with PPO.
- Check: the cloned policy is within 10 points of scripted Hard. After PPO
  fine-tuning it beats scripted Hard.

**Phase 4: curriculum and opponent pool.**
- Grow to all maps, full armies, weather and night.
- Sample opponents from a pool: Easy, Normal, Hard, base:hard, and earlier
  snapshots of the policy itself.
- Check: at least 60% against scripted Hard in mirror duels, and at least 55%
  in asymmetric duels.

**Phase 5: self-play league.**
- Prioritised fictitious self-play: play more against the opponents you lose
  to.
- Track ratings (Elo or TrueSkill) across snapshots.
- Check: rating keeps rising, and the policy still beats the scripted AI (no
  forgetting).

**Phase 6: in the game.**
- ONNX export, `tract` inference and a "Learned" difficulty in the menu.
- Measure inference cost.
- Play-test with `--record-script` sessions.
- Check: the frame rate is unaffected, and human play-testers find it a
  better opponent.

## 5. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Long horizon, sparse reward: no learning | Small battles first, shaped reward, behaviour cloning bootstrap |
| Overfitting to the scripted AI's quirks | Opponent pool, self-play league, asymmetric duels as the main metric |
| Reward hacking (hiding, router farming) | Duel win rate is the only success metric; remnant-army rule; time penalty |
| Too slow to train | Coarser decisions, small battles, many-core CPU machine |
| Superhuman micro that isn't fun | Limit actions per second, keep a reaction delay, play-test |
| Sim changes invalidate trained policies | Version the observation/action spec; retrain or fine-tune after rule changes |

## 6. Prerequisites already in the repo

- Deterministic sim and replays (`sim_core`, `headless replay-check`).
- Fair evaluation: `headless duel` (mirror or `--asym`, swapped sides,
  confidence interval, per-plan breakdown) and `duel-trace` for inspecting one
  battle.
- Frozen benchmark opponent: `crates/ai_baseline`.
- `AI_ABLATE` switch for measuring what each scripted behaviour is worth.
- Scripted input and recording in the game (`--input-script`,
  `--record-script`) for play-testing the learned AI with people.

## 7. Suggested first step

Phase 0 (parameter tuning) needs no new dependencies and improves the AI
players use today. Phase 1 (the environment crate) is the foundation for
everything after it. Both can start independently.
