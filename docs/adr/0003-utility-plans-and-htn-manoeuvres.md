# 3. The AI scores its plans and plans manoeuvres with an HTN

Date: 2026-12-25. Status: accepted.

## Context

The general chose its plan by fixed rules. Every new plan needed conditions
against every other one, and adding rules had stopped helping: refusing a flank
and a bigger reserve made no measurable difference, and Hard was no better than
Normal ([AI_RESULTS.md](../AI_RESULTS.md)). Nothing made units work together over
several stages, such as cavalry waiting for the line to pin the enemy.

## Decision

- **Utility AI for the plan.** Every possible plan gets a score from the same
  few factors, and the best one wins. The current plan gets a bonus, so the army
  doesn't march to and fro. What a role allows is a rule, not a score: an attacker
  never waits, and whoever waited in vain doesn't start waiting again.
- **A small HTN planner for manoeuvres** (`htn.rs`): hammer and anvil, feigned
  retreat, refuse and counterattack, breakthrough. It works on a few facts, not on
  positions. `commander/manoeuvre.rs` carries out the steps. Units in a manoeuvre
  get orders from there alone; every step has a time limit, and when one fails the
  units go back to their role.
- **All numbers in one struct** (`AiParams`), so that personalities, the kinds of
  the armies and the optimiser can all change them in the same way.
- **CMA-ES to tune them** (`headless tune`), against several opponents, never on
  the maps and seeds that the result is checked with.

Not chosen: behaviour trees or GOAP, which would reorganise the rules without
making better decisions; a language model, which is slow, not reproducible and
poor at timing; reinforcement learning for now (see [RL_PLAN.md](../RL_PLAN.md)),
because a change of rules makes a trained policy worthless.

Tried and dropped: letting Hard play its choices through in a small model of the
battle. It made Hard 15 points weaker ([AI_RESULTS.md](../AI_RESULTS.md)).

## Consequences

- A new plan needs a score, and a new manoeuvre needs methods and steps. Neither
  needs changes to the others.
- The AI still reads the battle only through `SideView`, influence maps included.
- The first night of tuning gained nothing, so the hand-set numbers stayed. It may
  be worth another night when rules or units change.
- The frozen `ai_baseline_v2` crate is the AI from before this change.
