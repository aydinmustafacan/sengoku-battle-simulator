# 2. The attacker gets a bigger army

Date: 2026-12-25. Status: accepted; the share is 10% since [record 5](0005-slower-fights-and-weaker-missiles.md).

## Context

Since [record 1](0001-time-limit-and-battle-roles.md) one side has to attack
and the other wins by still being there after 20 minutes. Once the AI played
those roles, the defender almost always won with equal armies: it stands still,
rested and in good order, and shoots at whoever comes. The attacker won 8% of 36
simulated battles between two Hard AIs (River Crossing left out). Taking away
all missiles only raised that to 22%, so arrows are not the main reason.

With more units for the attacker: 36% with 30% more, 42% with 50% more and 67%
with twice as many (36 battles each, so give or take 16 points).

## Decision

In custom battles the attacker may spend 50% more than the defender, whoever
attacks: at 8,000 koku, 12,000 against 8,000. The limit on units grows the same
way, from 20 to 30. The menu shows both budgets.

The rules of combat stay the same for both sides. The historical battles keep
their armies.

## Consequences

- Between equal AIs the attacker now wins about half of the battles at Normal
  and Hard, and about a third at Easy. Numbers are in
  [AI_RESULTS.md](../AI_RESULTS.md).
- Without a time limit, as in the tutorial, waiting gains nothing and the AI
  plays no role.
- Attacking with the same budget setting gives a bigger battle than before.
- `duel` gives the defender two thirds of the attacker's army instead of a copy.
  Its scores can't be compared with those from before.
- The share is `army_budget` in `crates/sim_core/src/setup.rs`.
