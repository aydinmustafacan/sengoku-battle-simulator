# 4. Hard fights by forecasts, and its skills are kept only if they are measured to help

Date: 2026-12-26. Status: accepted.

## Context

Scored plans and manoeuvres (ADR 3) made Hard more varied but hardly stronger:
54% against the version before. We didn't know why. So we first measured what
the simulation rewards, and only then changed the AI.

Two findings shaped everything else ([AI_RESULTS.md](../AI_RESULTS.md)):

- About nine in ten units that break have never been in melee. The first full
  volley decides, while plans, flanks and manoeuvres mostly come after that.
- Most units that break come back. An army that keeps feeding them in one by one
  loses them for good.

## Decision

- **A tactical layer below the plans, for Hard only**, with a file for each skill in
  `crates/ai/src/commander`: `firepower`, `regroup` (also stepping out of
  range), `pursuit`, `targets`, `assault`. Normal and Easy stay as they were,
  and a test compares their orders with the frozen AI's.
- **One small forecast model** (`odds.rs`) instead of rules of thumb: when does a
  unit break under these arrows, and who breaks first hand to hand? It follows the
  morale rules and was fitted to thousands of simulated fights.
- **Three ways to measure, from cheap to dear:** the exam (10 small situations, half
  a minute), copied battles that go on with other orders, and duels against the
  frozen AI. A skill stays if the exam gets better and the duels don't get worse.
  Each has a name for `AI_ABLATE`.
- **A learned judge for defenders** (`evaluator.rs`): small decision trees, stored as
  text, say every now and then whether to charge, shoot it out or pull back for a minute. They were
  learned from copied battles. Attackers don't ask it, and it can't send a defender
  away from its position: those are rules, not something to learn.

Tried and dropped, all in the results: counterattacks from the position, wider
fronts, seeking out archers, horsemen raiding archers, saving the general's rally,
and looking 40 s ahead with the forecasts.

## Consequences

- If morale or missile rules change, run `headless fights` and refit the constants
  in `odds.rs`, and `headless forks` and `learn` for the judge; then run the exam and a duel.
- `Battle` and the generals can be copied. A copy must go on exactly like the original,
  so new state must not live outside them.
- Hard is now clearly stronger than Normal, which players will notice.
- The frozen `ai_baseline_v3` crate is the AI from before this change.
