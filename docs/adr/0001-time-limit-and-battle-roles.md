# 1. Battles have a time limit, an attacker and a defender

Date: 2026-12-25. Status: accepted.

## Context

Battles ran for up to 40 minutes and ended in a draw when the time was up. In
560 simulated small-army battles, 17 did. In 16 of those one side had already
lost about 80% of its soldiers, but the winner's infantry (rightly) doesn't
chase the horsemen who are left. Nothing made either side come out and fight,
so an army could stall.

Half of all battles are over within 7 to 11 minutes, and about 4% take longer
than 20.

## Decision

One army attacks, the other defends, and battles last at most 20 minutes.

When the 20 minutes are up:

- The attacker wins if the defender has lost at least 80% of its force. What's
  left of the defender retreats.
- Otherwise the defender wins for holding the field, so there are no more draws
  on time.

In addition:

- **Decided battles end early.** If either side has lost at least 80% and there
  has been no fighting for a minute, the beaten side retreats at once.
- **If both sides have lost at least 80%**, the attacker also needs more
  soldiers left than the defender. This holds for both cases above.
- **Units that are fleeing count as lost at the time limit**, so a defender
  isn't saved by men who are running away. For the early ending they don't, as
  long as they may still rally: in a simulated battle, an army that had 27%
  dead and most of the rest fleeing came back and won. The general's bodyguard
  doesn't count, as in the existing rule that an army with less than 10% of its
  soldiers still fighting is routed.
- **Fighting** means that somebody is hit, killed or shoots.

Who attacks:

| Battle | Attacker |
|---|---|
| Custom | the player's choice; the player by default |
| Nagashino | Takeda (the player defends) |
| Okehazama | Oda (the player) |
| Sekigahara | Eastern Army (the player); less clear-cut historically |
| Tutorial | the player, without a time limit |

## Consequences

- The clock favours the defender, so it is the attacker who must act.
- A battle can still be a draw if both armies break at the same moment.
- Replays store the attacker. Older ones have none, and are played back by the
  old rules, so they still match.
- The AI doesn't know its role yet: a defending AI still marches out, and an
  attacking one doesn't hurry. That is the next change, because it affects how
  well the AI plays and has to be measured separately.
- The rules are in `crates/sim_core/src/victory.rs`.
